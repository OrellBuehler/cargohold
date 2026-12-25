use std::{mem, sync::Arc};

use cargohold_auth::can_access_admin;
use cargohold_contracts::{
    AllOr, BuildFormState, Document, Error, Field, FieldOperation, FormStateResult, Req, Result,
    Value, json,
};
use http::StatusCode;
use tracing::error;

use crate::{
    entity,
    form_data::from_form_state,
    form_state::Build,
    locking,
    preview::Preview,
    schema::{self, Paths, Schema},
};

fn problem(message: impl Into<String>) -> Error {
    Error::api(message, StatusCode::INTERNAL_SERVER_ERROR)
}

pub(crate) fn operation(name: Option<&str>) -> FieldOperation {
    match name {
        Some("create") => FieldOperation::Create,
        Some("read") => FieldOperation::Read,
        _ => FieldOperation::Update,
    }
}

pub(crate) fn formatted(req: &Req, error: &Error) -> Value {
    let mut formatted = Document::new();
    if let Some(data) = &error.data {
        formatted.insert("name".into(), error.name.as_ref().into());
        formatted.insert("data".into(), data.clone());
    }
    let is_shown = error.is_public || req.cms.config.debug;
    let message = if is_shown {
        error.message.as_str()
    } else {
        "Something went wrong."
    };
    formatted.insert("message".into(), message.into());
    json!({ "errors": [formatted] })
}

fn is_first_user_request(req: &Req, args: &BuildFormState) -> bool {
    let config = &req.cms.config;
    let Some(slug) = &config.admin.user else {
        return false;
    };
    let has_local_strategy = config
        .collection(slug)
        .and_then(|users| users.auth.get())
        .is_some_and(|auth| !auth.disable_local_strategy.is_enabled());
    let path = args.schema_path.as_deref().unwrap_or(slug);
    let is_nested = path
        .strip_prefix(slug.as_str())
        .is_some_and(|rest| rest.starts_with('.'));
    has_local_strategy
        && args.collection_slug.as_ref() == Some(slug)
        && args.id.is_none()
        && args.global_slug.is_none()
        && args.widget_slug.is_none()
        && (path == slug || is_nested)
        && match args.operation.as_deref() {
            Some("create") => true,
            Some("update") => is_nested,
            _ => false,
        }
}

pub(crate) async fn call(req: Req, args: BuildFormState) -> Result<Value> {
    if req.user.is_none() {
        if !is_first_user_request(&req, &args) {
            return Err(Error::unauthorized(&req.i18n));
        }
        can_access_admin(&req).await?;
    }
    match build(&req, args).await {
        Ok(result) => Ok(json!(result)),
        Err(error) if error.status == StatusCode::UNAUTHORIZED => Err(error),
        Err(error) => {
            error!("There was an error building form state: {error}");
            Ok(formatted(&req, &error))
        }
    }
}

fn widget_fields(req: &Req, slug: &str) -> Option<Vec<Field>> {
    let widgets = &req.cms.config.admin.dashboard.widgets;
    let widget = widgets.iter().find(|widget| widget.slug == slug)?;
    Some(widget.fields.clone())
}

pub(crate) async fn build(req: &Req, mut args: BuildFormState) -> Result<FormStateResult> {
    let collection = args.collection_slug.as_deref();
    let slug = collection
        .or(args.global_slug.as_deref())
        .or(args.widget_slug.as_deref());
    let Some(slug) = slug else {
        return Err(problem(
            "Either collectionSlug, globalSlug, or widgetSlug must be provided",
        ));
    };
    let entity = match collection.or(args.global_slug.as_deref()) {
        Some(_) => Some(entity::find(req, collection, args.global_slug.as_deref())?),
        None => None,
    };
    let root = match &entity {
        Some(entity) => entity::fields(req, entity),
        None => widget_fields(req, slug).unwrap_or_default(),
    };
    let schema_path = args.schema_path.clone().unwrap_or_else(|| slug.into());
    let fields = if schema_path == slug {
        root
    } else {
        let config = &req.cms.config;
        match schema::find(config, &root, &Paths::root(slug), &schema_path) {
            Some(Schema::Fields(fields)) => fields,
            Some(Schema::Field(field)) => match &field.kind {
                cargohold_contracts::FieldKind::Blocks(_) => vec![field],
                _ if field.fields().is_empty()
                    || matches!(field.kind, cargohold_contracts::FieldKind::Tabs(_)) =>
                {
                    return Err(problem(format!(
                        "The field found in fieldSchemaMap for \"{schema_path}\" does not contain any subfields."
                    )));
                }
                _ => field.fields().to_vec(),
            },
            None => {
                return Err(problem(format!(
                    "Could not find \"{schema_path}\" in the fieldSchemaMap"
                )));
            }
        }
    };
    let id = args.id.take().filter(|_| args.collection_slug.is_some());
    let previous = args.form_state.take().unwrap_or_default();
    let mut data = args
        .data
        .take()
        .unwrap_or_else(|| from_form_state(&previous));
    if let Some(id) = &id
        && !cargohold_fields::js::is_truthy(data.get("id"))
    {
        data.insert("id".into(), id.clone().into());
    }
    let file = entity
        .as_ref()
        .and_then(entity::collection)
        .filter(|collection| collection.upload.is_enabled())
        .and_then(|_| previous.get("file").cloned());

    let mut form = Build::new(req, schema_path);
    form.entity.clone_from(&entity);
    form.id.clone_from(&id);
    form.operation = operation(args.operation.as_deref());
    form.document = args.document_form_state.as_ref().map(from_form_state);
    form.block = args
        .initial_block_form_state
        .as_ref()
        .map(from_form_state)
        .or_else(|| args.initial_block_data.take());
    form.permissions = args
        .doc_permissions
        .take()
        .and_then(|permissions| permissions.fields)
        .or_else(|| Some(AllOr::default()));
    form.preferences = args.doc_preferences.take().unwrap_or_default();
    form.previous = previous;
    form.read_only = args.read_only;
    form.render_all = args.render_all_fields;
    form.select = args.select.take();
    form.skip_validation = args.skip_validation;
    let needs_data =
        args.return_frontend_url || args.return_live_preview_url || args.return_preview_url;
    let sent = if needs_data {
        Arc::new(data.clone())
    } else {
        Arc::default()
    };
    let mut state = form.run(&fields, mem::take(&mut data)).await?;
    if let Some(file) = file {
        state.insert("file".into(), file);
    }

    let mut result = FormStateResult::new(state);
    let Some(entity) = &entity else {
        return Ok(result);
    };
    if args.return_lock_status {
        result.locked_state =
            locking::lock(req, entity, id.as_ref(), args.update_last_edited).await?;
    }
    if args.check_for_stale_data
        && let Some(original) = args.original_updated_at.as_deref()
        && !original.is_empty()
    {
        result.stale_data_state =
            locking::stale_data(req, entity, id.as_ref(), original).await;
    }
    if needs_data {
        let preview = Preview {
            req,
            entity,
            data: sent,
        };
        let frontend_url = preview.frontend_url().await;
        if args.return_live_preview_url {
            result.live_preview_url = preview.live_preview_url(frontend_url.clone()).await;
        }
        if args.return_preview_url {
            result.preview_url = preview.preview_url(frontend_url.clone()).await;
        }
        if args.return_frontend_url {
            result.frontend_url = frontend_url;
        }
    }
    Ok(result)
}
