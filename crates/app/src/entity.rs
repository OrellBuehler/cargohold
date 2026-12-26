use cargohold_contracts::{
    Authorship, Autosave, Collection, CollectionVersions, Drafts, Error, Field, FieldKind, Global,
    GlobalVersions, Labels, Relation, Result, SchedulePublish, Toggle, Virtual,
};
use cargohold_fields::{created_by, updated_by};

use crate::{
    base_fields::{status_field, timestamp_field},
    fields::{FieldSanitizer, Place, Shared, any_localized},
    hierarchy, invalid,
    labels::{format_labels, to_words},
    merge::merge_base_fields,
    position_of, uploads,
};

fn add_authorship(fields: &mut Vec<Field>, authorship: &mut Toggle<Authorship>, users: &[String]) {
    let wanted = match authorship {
        Toggle::Unset => Authorship::default(),
        Toggle::Enabled(authorship) => *authorship,
        Toggle::Disabled => Authorship {
            created_by: false,
            updated_by: false,
        },
    };
    *authorship = wanted.into();
    for (is_wanted, name) in [
        (wanted.created_by, "createdBy"),
        (wanted.updated_by, "updatedBy"),
    ] {
        match position_of(fields, name) {
            Some(own) if wanted.created_by || wanted.updated_by => {
                if let FieldKind::Relationship(kind) = &mut fields[own].kind
                    && kind.relation_to.collections().iter().all(String::is_empty)
                {
                    kind.relation_to = Relation::Many(users.to_vec());
                }
            }
            None if is_wanted && !users.is_empty() => fields.push(if name == "createdBy" {
                created_by().relation_to(users.to_vec()).into()
            } else {
                updated_by().relation_to(users.to_vec()).into()
            }),
            _ => {}
        }
    }
}

fn add_timestamps(fields: &mut Vec<Field>, has_trash: bool, is_indexed: bool) {
    for (name, label) in [
        ("updatedAt", "general:updatedAt"),
        ("createdAt", "general:createdAt"),
        ("deletedAt", "general:deletedAt"),
    ] {
        if (name != "deletedAt" || has_trash) && position_of(fields, name).is_none() {
            let mut field = timestamp_field(name, label);
            field.index = is_indexed;
            fields.push(field);
        }
    }
}

fn sanitize_drafts(drafts: &mut Toggle<Drafts>, fields: &mut Vec<Field>, is_localized: bool) {
    let Toggle::Enabled(drafts) = drafts else {
        *drafts = Toggle::Disabled;
        return;
    };
    drafts.localize_status = is_localized && any_localized(fields);
    if drafts.autosave.is_unset() {
        drafts.autosave = Toggle::<Autosave>::Disabled;
    }
    if drafts.schedule_publish.is_unset() {
        drafts.schedule_publish = Toggle::<SchedulePublish>::Disabled;
    }
    merge_base_fields(fields, vec![status_field(drafts.localize_status)]);
}

pub(crate) fn sanitize_collection(collection: &mut Collection, shared: &Shared) -> Result<()> {
    hierarchy::prepare(collection)?;
    add_authorship(
        &mut collection.fields,
        &mut collection.authorship,
        &shared.users,
    );
    let mut reserved = Vec::new();
    if collection.upload.is_enabled() {
        reserved.extend(["file", "_transforms"]);
    }
    if let Some(auth) = collection.auth.get()
        && !auth.disable_local_strategy.is_enabled()
    {
        reserved.extend(["salt", "hash"]);
    }
    let sanitizer = FieldSanitizer {
        shared,
        reserved: &reserved,
    };
    let place = Place {
        allows_joins: true,
        ..Place::default()
    };
    sanitizer.all(&mut collection.fields, &place)?;

    if collection.auth.is_enabled() {
        collection.disable_duplicate.get_or_insert(true);
    }
    if !collection.endpoints.is_disabled() {
        let mut endpoints = collection.endpoints.get().cloned().unwrap_or_default();
        if let Some(auth) = collection.auth.get() {
            endpoints.extend(cargohold_auth::endpoints(auth));
        }
        if collection.upload.is_enabled() {
            endpoints.extend(cargohold_files::endpoints());
        }
        collection.endpoints = endpoints.into();
    }
    if collection.timestamps {
        add_timestamps(&mut collection.fields, collection.trash, true);
    }
    let defaults = format_labels(&collection.slug);
    let own = collection.labels.take().unwrap_or_default();
    let is_empty = |label: &cargohold_contracts::Label| matches!(label, cargohold_contracts::Label::Text(text) if text.is_empty());
    collection.labels = Some(Labels {
        plural: if is_empty(&own.plural) {
            defaults.plural
        } else {
            own.plural
        },
        singular: if is_empty(&own.singular) {
            defaults.singular
        } else {
            own.singular
        },
    });

    if collection.versions.is_unset() {
        collection.versions = CollectionVersions::new().into();
    }
    if let Toggle::Enabled(versions) = &mut collection.versions {
        if !collection.timestamps {
            return Err(Error::configuration(
                "TimestampsRequired",
                format!(
                    "Timestamps are required in the collection {} because you have opted in to Versions.",
                    collection.slug
                ),
            ));
        }
        sanitize_drafts(
            &mut versions.drafts,
            &mut collection.fields,
            shared.is_localized,
        );
    }
    collection.admin.use_as_title.get_or_insert("id".into());
    hierarchy::sanitize(collection)?;

    if let Toggle::Enabled(upload) = &mut collection.upload {
        if upload.static_dir.as_ref().is_none_or(String::is_empty) {
            upload.static_dir = Some(collection.slug.clone());
        }
        if collection.admin.use_as_title.as_deref() == Some("id") {
            collection.admin.use_as_title = Some("filename".into());
        }
        let fields = uploads::base_fields(upload, &shared.upload_transforms);
        merge_base_fields(&mut collection.fields, fields);
        let hook = cargohold_files::before_read();
        collection.hooks.before_read.insert(0, hook);
    }
    if let Toggle::Enabled(auth) = &mut collection.auth {
        if let Toggle::Enabled(username) = &mut auth.login_with_username
            && !username.allow_email_login
        {
            username.require_username = true;
        }
        if auth.refresh_tokens.is_enabled() && !auth.use_sessions {
            return Err(Error::internal(format!(
                "Collection \"{}\": auth.refreshTokens requires auth.useSessions",
                collection.slug
            )));
        }
        let fields = cargohold_auth::fields(auth, &collection.fields);
        merge_base_fields(&mut collection.fields, fields);
        if let Some(hook) = cargohold_auth::before_read(auth) {
            collection.hooks.before_read.insert(0, hook);
        }
    }
    let access = std::mem::take(&mut collection.access);
    collection.access = cargohold_auth::collection_access(&collection.slug, access);
    check_title(collection)?;
    check_thumbnail(collection)
}

fn top_level<'a>(fields: &'a [Field], found: &mut Vec<&'a Field>) {
    for field in fields {
        if field.affects_data() {
            found.push(field);
        } else {
            top_level(field.fields(), found);
        }
    }
}

fn check_title(collection: &Collection) -> Result<()> {
    let slug = &collection.slug;
    let title = collection.admin.use_as_title.as_deref().unwrap_or("id");
    if title.contains('.') {
        return Err(invalid(format!(
            "\"useAsTitle\" cannot be a nested field. Please specify a top-level field in the collection \"{slug}\""
        )));
    }
    let has_login = collection.auth.is_enabled();
    if title == "id" || (has_login && title == "email") {
        return Ok(());
    }
    let mut fields = Vec::new();
    top_level(&collection.fields, &mut fields);
    let Some(field) = fields.iter().find(|field| field.name() == Some(title)) else {
        return Err(invalid(format!(
            "The field \"{title}\" specified in \"admin.useAsTitle\" does not exist in the collection \"{slug}\""
        )));
    };
    if !has_login && matches!(field.virtual_field, Some(Virtual::Unstored(true))) {
        return Err(invalid(format!(
            "The field \"{title}\" specified in \"admin.useAsTitle\" in the collection \"{slug}\" is virtual. A virtual field can be used as the title only when linked to a relationship field."
        )));
    }
    Ok(())
}

fn check_thumbnail(collection: &mut Collection) -> Result<()> {
    let slug = &collection.slug;
    let mut fields = Vec::new();
    top_level(&collection.fields, &mut fields);
    let is_upload = |field: &&Field| matches!(field.kind, FieldKind::Upload(_));
    let Some(name) = collection.admin.use_as_thumbnail.as_deref() else {
        let first = fields.iter().find(|field| is_upload(field));
        collection.admin.use_as_thumbnail = first.and_then(|field| field.name()).map(str::to_owned);
        return Ok(());
    };
    if name.contains('.') {
        return Err(invalid(format!(
            "\"useAsThumbnail\" cannot be a nested field. Please specify a top-level field in the collection \"{slug}\""
        )));
    }
    match fields.iter().find(|field| field.name() == Some(name)) {
        Some(field) if is_upload(field) => Ok(()),
        Some(_) => Err(invalid(format!(
            "The field \"{name}\" specified in \"admin.useAsThumbnail\" in the collection \"{slug}\" must be of type \"upload\""
        ))),
        None => Err(invalid(format!(
            "The field \"{name}\" specified in \"admin.useAsThumbnail\" does not exist in the collection \"{slug}\""
        ))),
    }
}

pub(crate) fn sanitize_global(global: &mut Global, shared: &Shared) -> Result<()> {
    let slug = global.slug.clone();
    global.label.get_or_insert_with(|| to_words(&slug).into());
    add_authorship(&mut global.fields, &mut global.authorship, &shared.users);
    let sanitizer = FieldSanitizer {
        shared,
        reserved: &[],
    };
    sanitizer.all(&mut global.fields, &Place::default())?;
    if global.versions.is_unset() {
        global.versions = GlobalVersions::new().into();
    }
    if let Toggle::Enabled(versions) = &mut global.versions {
        sanitize_drafts(
            &mut versions.drafts,
            &mut global.fields,
            shared.is_localized,
        );
    }
    add_timestamps(&mut global.fields, false, false);
    let access = std::mem::take(&mut global.access);
    global.access = cargohold_auth::global_access(&slug, access);
    Ok(())
}
