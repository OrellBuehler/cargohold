use cargohold_contracts::{
    Config, Error, ImageSize, Result, Upload, UploadTransformer, Value, VariantOwner,
};
use indexmap::IndexMap;

use crate::mime::{matches_type, overlap};

const RESERVED: &[&str] = &[
    "filename",
    "mimeType",
    "filesize",
    "width",
    "height",
    "url",
    "thumbnailURL",
    "variants",
    "focalX",
    "focalY",
];

pub fn owners<'a>(upload: &'a Upload, mime_type: &str) -> impl Iterator<Item = &'a VariantOwner> {
    let has_type = move |owner: &&VariantOwner| {
        let mut patterns = owner.mime_types.iter();
        !mime_type.is_empty() && patterns.any(|pattern| matches_type(mime_type, pattern))
    };
    upload.variant_owners.iter().filter(has_type)
}

pub fn owner_of<'a>(
    upload: &'a Upload,
    mime_type: &str,
    variant: &str,
) -> Option<&'a VariantOwner> {
    let is_owner = |owner: &&VariantOwner| owner.variant_names.iter().any(|name| name == variant);
    owners(upload, mime_type).find(is_owner)
}

pub fn hook_owners<'a>(
    upload: &'a Upload,
    mime_type: &str,
    transformers: &'a [UploadTransformer],
) -> impl Iterator<Item = (&'a VariantOwner, &'a UploadTransformer)> {
    owners(upload, mime_type).filter_map(|owner| {
        let transformer = transformers.iter().find(|one| one.slug == owner.slug)?;
        transformer.transform_variant.as_ref()?;
        Some((owner, transformer))
    })
}

fn is_same_admin(left: Option<&Value>, right: Option<&Value>) -> bool {
    match (left, right) {
        (Some(Value::Object(left)), Some(Value::Object(right))) => left
            .keys()
            .chain(right.keys())
            .all(|key| is_same_admin(left.get(key), right.get(key))),
        (Some(Value::Object(only)), None) | (None, Some(Value::Object(only))) => {
            only.values().all(|value| is_same_admin(Some(value), None))
        }
        (left, right) => left == right,
    }
}

fn is_same_registration(left: &ImageSize, right: &ImageSize) -> bool {
    let admin = |size: &ImageSize| Value::Object(size.admin.clone());
    left.generate_image_name.is_some() == right.generate_image_name.is_some()
        && is_same_admin(Some(&admin(left)), Some(&admin(right)))
}

fn owner_errors(
    slug: &str,
    upload: &Upload,
    transformer: &UploadTransformer,
    variants: &[ImageSize],
) -> Vec<String> {
    let mut errors = Vec::new();
    let own = &transformer.slug;
    for owner in &upload.variant_owners {
        if owner.slug == *own {
            errors.push(format!(
                "collections.\"{slug}\": \"{own}\" already registered variants on \"{slug}\"."
            ));
            continue;
        }
        let shared = transformer.mime_types.iter().find(|pattern| {
            let mut others = owner.mime_types.iter();
            others.any(|other| overlap(pattern, other))
        });
        for variant in variants {
            let name = &variant.name;
            if !owner.variant_names.contains(name) {
                continue;
            }
            let place = format!("collections.\"{slug}\".variants.\"{name}\"");
            let other = &owner.slug;
            if let Some(shared) = shared {
                errors.push(format!(
                    "{place}: \"{own}\" and \"{other}\" both make it for \"{shared}\". A variant name \
                     can have only one owner for each MIME type."
                ));
            }
            let existing = upload.variants.iter().find(|size| size.name == *name);
            if existing.is_some_and(|existing| !is_same_registration(existing, variant)) {
                errors.push(format!(
                    "{place} has different `admin` or `generateImageName` options in \"{other}\" and \
                     \"{own}\". Give the shared name the same options."
                ));
            }
        }
    }
    errors
}

fn name_errors(slug: &str, variants: &[ImageSize]) -> Vec<String> {
    let mut errors = Vec::new();
    for (index, variant) in variants.iter().enumerate() {
        let name = &variant.name;
        let place = format!("collections.\"{slug}\".variants");
        if name.trim().is_empty() {
            errors.push(format!("{place} has an entry missing a valid `name`."));
            continue;
        }
        if variants[..index].iter().any(|other| other.name == *name) {
            errors.push(format!("{place} has a duplicate size name: \"{name}\"."));
        }
        if name.contains(['/', '\\']) || name.contains("..") {
            errors.push(format!(
                "{place} uses name \"{name}\", which contains a path separator or \"..\". Size names are \
                 part of file names."
            ));
        }
        if RESERVED.contains(&name.as_str()) {
            errors.push(format!(
                "{place} uses reserved name \"{name}\", which collides with a built-in upload field. \
                 Choose a different name."
            ));
        }
        let mut keys = variant.uses_transform_keys.iter().flatten();
        if keys.any(String::is_empty) {
            errors.push(format!(
                "{place}.\"{name}\".usesTransformKeys must be an array of non-empty strings."
            ));
        }
    }
    errors
}

pub fn register_upload_variants(
    mut config: Config,
    transformer: &str,
    collections: impl IntoIterator<Item = (impl Into<String>, Vec<ImageSize>)>,
) -> Result<Config> {
    let mut errors = Vec::new();
    let mut own = config.settings.upload.transformers.iter();
    let own = own.find(|one| one.slug == transformer).cloned();
    if own.is_none() {
        errors.push(format!(
            "no transformer in `upload.transformers` has the slug \"{transformer}\". Pass the slug of the \
             transformer that registers the variants."
        ));
    }
    let collections = collections.into_iter();
    let collections: Vec<_> = collections
        .map(|(slug, variants)| (slug.into(), variants))
        .collect();
    for (slug, variants) in &collections {
        let collection = config.collections.iter().find(|one| one.slug == *slug);
        let Some(collection) = collection else {
            errors.push(format!(
                "collections.\"{slug}\" does not match any configured collection slug."
            ));
            continue;
        };
        if !collection.upload.is_enabled() {
            errors.push(format!(
                "collections.\"{slug}\" targets a collection whose `upload` option is not set. Enable \
                 uploads on \"{slug}\" first."
            ));
            continue;
        }
        if let (Some(upload), Some(own)) = (collection.upload.get(), &own) {
            errors.extend(owner_errors(slug, upload, own, variants));
        }
        errors.extend(name_errors(slug, variants));
    }
    let Some(own) = own.filter(|_| errors.is_empty()) else {
        return Err(Error::internal(format!(
            "Invalid upload variants from transformer \"{transformer}\":\n{}",
            errors.join("\n")
        )));
    };

    for (slug, variants) in collections {
        let collection = config.collections.iter_mut().find(|one| one.slug == slug);
        let Some(collection) = collection.filter(|_| !variants.is_empty()) else {
            continue;
        };
        let mut upload = collection.upload.get().cloned().unwrap_or_default();
        let transform_keys = variants.iter().filter_map(|variant| {
            Some((variant.name.clone(), variant.uses_transform_keys.clone()?))
        });
        upload.variant_owners.push(VariantOwner {
            mime_types: own.mime_types.clone(),
            slug: transformer.into(),
            variant_names: variants.iter().map(|one| one.name.clone()).collect(),
            variant_transform_keys: transform_keys.collect::<IndexMap<_, _>>(),
        });
        let known: Vec<_> = upload.variants.iter().map(|one| one.name.clone()).collect();
        let new = variants
            .into_iter()
            .filter(|one| !known.contains(&one.name));
        upload.variants.extend(new.map(|variant| ImageSize {
            admin: variant.admin,
            generate_image_name: variant.generate_image_name,
            ..ImageSize::new(variant.name)
        }));
        collection.upload = upload.into();
    }
    Ok(config)
}
