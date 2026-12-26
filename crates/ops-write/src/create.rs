use std::sync::Arc;

use cargohold_auth::{ensure_username_or_email, register, send_verification_email};
use cargohold_contracts::{
    AccessArgs, Create, Document, DocumentExt, Entity, Error, FieldError, HookOperation,
    OperationArgs, Req, Result, Value, db, execute_access,
};
use cargohold_fields::fill_empty_slugs;
use cargohold_files::{
    Downloads, FileOperation, Generate, Managed, generate, store_files, take_upload_data,
};
use cargohold_hooks::{after_operation, before_operation};
use cargohold_query::select_for;
use cargohold_versions::{
    SaveVersion, StatusIntent, StatusRequest, available_locales, has_drafts, has_status_by_locale,
    save_version,
};

use crate::{
    Collection,
    change::{Change, Changed, drafts},
    db_context,
    duplicate::{Source, duplicate_source},
    read::{ReadOptions, with_collection},
    validate::{Stored, check_all_locales},
    with_file,
};

fn status_for_all(req: &Req, collection: &Collection, args: &Create) -> Option<&'static str> {
    StatusRequest::new(args.draft, args.publish_all_locales, false).status(
        req,
        drafts(collection),
        None,
    )
}

pub(crate) async fn create(req: Req, collection: Collection, mut args: Create) -> Result<Document> {
    let override_access = args.override_access;
    let req = with_file(&req, args.file.as_ref());
    let external = if collection.upload.is_enabled() && !override_access {
        take_upload_data(&mut args.data, args.file.as_ref(), true)?
    } else {
        None
    };
    let status = status_for_all(&req, &collection, &args);
    let intent = StatusIntent::set(&mut args.data, status);
    ensure_username_or_email(&req, &collection, &args.data, None)?;
    let mut args = before_operation(
        &req,
        &collection,
        HookOperation::Create,
        override_access,
        args,
    )
    .await?;
    let req = with_file(&req, args.file.as_ref());
    let status = status_for_all(&req, &collection, &args);
    let status = StatusIntent::reconcile(intent, &mut args.data, status);
    let is_draft = args.draft && has_drafts(&collection);
    if is_draft {
        args.data.insert("_status".into(), "draft".into());
    }
    let operation_args = OperationArgs::from(args.clone());
    let source = match &args.duplicate_from_id {
        Some(id) => {
            let locales = args.selected_locales.as_deref().unwrap_or_default();
            duplicate_source(&req, &collection, id, locales, is_draft, override_access).await?
        }
        None => Source::default(),
    };
    if !override_access {
        let access_args = AccessArgs {
            data: Some(Arc::new(args.data.clone())),
            ..AccessArgs::new(&req, &collection.slug)
        };
        execute_access(collection.access.create.as_ref(), access_args, false).await?;
    }

    let operation = match &args.duplicate_from_id {
        Some(_) => FileOperation::Duplicate,
        None => FileOperation::Create,
    };
    let upload = collection.upload.get();
    let downloads = Downloads::default();
    let generated = generate(Generate {
        req: &req,
        collection: &collection,
        operation,
        data: args.data,
        stored: &source.doc,
        downloads: &downloads,
        external,
        is_draft,
        overwrite_existing_files: args.overwrite_existing_files,
        requires_file: !is_draft
            && upload.is_some_and(|upload| upload.files_required_on_create != Some(false)),
    })
    .await?;
    let req = generated.req;

    let source_with_locales = Arc::new(source.with_locales);
    let change = Change {
        req: req.clone(),
        collection: collection.clone(),
        id: None,
        original_doc: Arc::new(source.doc),
        doc_with_locales: source_with_locales.clone(),
        fields_to_validate: None,
        is_draft,
        override_access,
        override_lock: false,
        status_for_all: status,
    };
    let Changed {
        data,
        mut with_locales,
        status: changed,
        ..
    } = change.before(generated.data).await?;
    let copied = source_with_locales.get("_status");
    let copied = copied.filter(|status| status.is_object());
    if status.is_some() && !changed.applies_to_all && changed.is_allowed && !changed.is_given {
        with_locales.extend(copied.map(|status| ("_status".into(), status.clone())));
    }
    if has_status_by_locale(&req, drafts(&collection)) {
        set_statuses(&req, &mut with_locales, copied, changed.applies_to_all).await?;
    }
    fill_empty_slugs(&req, &collection, &mut with_locales, override_access).await?;

    let request = StatusRequest::new(args.draft, args.publish_all_locales, false);
    if request.validates_all(&req, drafts(&collection), None, changed.applies_to_all) {
        check_all_locales(
            &req,
            &collection,
            None,
            &with_locales,
            Stored::default(),
            override_access,
        )
        .await?;
    }

    if collection.custom_id_type.is_some() && with_locales.id().is_none() {
        let missing = FieldError {
            label: None,
            locale: None,
            message: req.t("validation:required"),
            path: "id".into(),
            table_name: None,
        };
        let entity = Entity::Collection(&collection.slug);
        return Err(Error::validation(
            &req.i18n,
            Some(entity),
            None,
            vec![missing],
        ));
    }

    let files = generated.files;
    let stored_files = store_files(&req, &collection, &mut with_locales, files).await?;
    let doc = if collection.auth.is_enabled() {
        register(&req, &collection, with_locales).await?
    } else {
        let create = db::Create {
            custom_id: collection.custom_id_type.and_then(|_| with_locales.id()),
            ..db::Create::new(collection.slug.as_str(), with_locales)
        };
        req.cms.db.create(&db_context(&req), create).await?
    };
    let managed = stored_files.keep();
    let depth = managed.as_ref().and_then(Managed::depth);
    let options = ReadOptions {
        depth: depth.or(args.depth),
        draft: args.draft,
        override_access,
        populate: args.populate.map(Arc::new),
        select: select_for(&collection, HookOperation::Create, &req, args.select).map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
    };
    let doc = with_collection(&collection, doc);
    if collection.versions.is_enabled() {
        let id = doc
            .id()
            .ok_or_else(|| Error::internal("The database returned a document without an ID."))?;
        let version = SaveVersion {
            autosave: args.autosave,
            ..SaveVersion::new(id, doc.clone())
        };
        save_version(&req, &collection, version).await?;
    }
    if collection.auth.is_enabled()
        && !args.disable_verification_email
        && doc.text("email").is_some_and(|email| !email.is_empty())
        && let Some(token) = doc.text("_verificationToken")
    {
        send_verification_email(&req, &collection, &doc, token).await?;
    }
    let doc = change.after(data, doc, &options).await?;
    after_operation(
        &req,
        &collection,
        HookOperation::Create,
        override_access,
        &operation_args,
        doc,
    )
    .await
}

async fn set_statuses(
    req: &Req,
    doc: &mut Document,
    copied: Option<&Value>,
    applies_to_all: bool,
) -> Result<()> {
    let given = doc.get("_status").filter(|status| status.is_string());
    let mut statuses = match (doc.get("_status"), copied) {
        (Some(Value::Object(statuses)), _) => statuses.clone(),
        (_, Some(Value::Object(copied))) if applies_to_all && given.is_some() => copied.clone(),
        _ => Document::new(),
    };
    if applies_to_all {
        for locale in available_locales(req).await? {
            statuses.insert(locale, "published".into());
        }
    } else if let Some(given) = given {
        let localization = req.cms.config.localization.as_ref();
        let locales = localization.map_or(&[][..], |options| &options.locales);
        let locales = locales.iter().map(|locale| locale.code.clone());
        statuses.extend(locales.map(|locale| (locale, given.clone())));
    } else {
        return Ok(());
    }
    doc.insert("_status".into(), statuses.into());
    Ok(())
}
