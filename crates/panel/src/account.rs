use cargohold_contracts::{
    AllOr, BuildFormState, CollectionPermissions, Document, Element, EntityConfig,
    FieldPermissions, FindById, Id, Node, Permitted, Result, Value, json,
};

use crate::{
    build_form_state,
    component::{self, Props, panel, ui},
    context::Context,
    document::{
        permissions::permissions,
        state::{lock_holder, versions},
    },
    join::both,
    layout::language_options,
    preferences, url,
};

fn no_fields() -> Document {
    Document::from_iter([("fields".into(), json!({}))])
}

pub(crate) async fn account(context: &Context) -> Result<Option<Node>> {
    let req = &context.req;
    let config = &req.cms.config;
    let slug = config.admin.user.as_deref().unwrap_or_default();
    let id = req
        .user
        .as_ref()
        .and_then(|user| Id::from_value(user.get("id")?));
    let (Some(id), Some(collection)) = (id, config.collection(slug)) else {
        return Ok(None);
    };
    let entity = EntityConfig::Collection(collection.clone());
    let find = FindById::new(slug, id.clone()).depth(0).draft(true);
    let found = req.cms.operations.read.find_by_id(req.clone(), find).await;
    let doc = found.unwrap_or_else(|error| {
        tracing::error!("the account could not be read: {error}");
        None
    });
    let Some(mut doc) = doc else {
        return Ok(None);
    };
    doc.insert("collection".into(), slug.into());
    let key = format!("collection-{slug}-{id}");
    let (stored, (allowed, holder)) = both(
        preferences::get(req, &key),
        both(
            permissions(req, &entity, Some(&id), Some(&doc)),
            lock_holder(req, &entity, Some(&id)),
        ),
    )
    .await;
    let holder = holder?;
    let mut args = BuildFormState::new()
        .collection_slug(slug)
        .data(doc.clone())
        .doc_preferences(
            stored?
                .and_then(|value| value.as_object().cloned())
                .unwrap_or_else(no_fields),
        )
        .id(id.clone())
        .operation("update")
        .render_all_fields(true)
        .skip_validation(true);
    args.doc_permissions.clone_from(&allowed.document);
    let (form, versions) = both(
        build_form_state::build(req, args),
        versions(
            req,
            &entity,
            Some(&id),
            Some(&doc),
            allowed.document.as_ref(),
        ),
    )
    .await;
    let versions = versions?;
    let views = config.admin.components.get("views");
    let own = views.and_then(|views| views.get("account")?.get("Component"));
    let default_view = ui("DefaultEditView").into();
    let view = match own.and_then(component::parse) {
        Some(custom) => component::node_or(&custom, &Props::new(), default_view),
        None => default_view,
    };
    let settings =
        panel("AccountSettings").prop("languageOptions", json!(language_options(config)));
    let children: [Node; 4] = [
        panel("DocumentHeader").into(),
        ui("HydrateAuthProvider")
            .prop("permissions", json!(context.permissions))
            .into(),
        view,
        ui("AccountClient").into(),
    ];
    let props = component::props([
        ("currentEditor", holder.editor.unwrap_or_default().into()),
        ("docPermissions", json!(allowed.document).into()),
        ("lastUpdateTime", json!(holder.last_update).into()),
    ]);
    let provider = ui("DocumentInfoProvider")
        .props(props)
        .prop("AfterFields", settings)
        .prop("apiURL", url::api(config, &format!("/{slug}/{id}")))
        .prop("collectionSlug", slug)
        .prop("hasDeletePermission", allowed.can_delete)
        .prop("hasPublishedDoc", versions.has_published)
        .prop("hasPublishPermission", allowed.can_publish)
        .prop("hasSavePermission", allowed.can_save)
        .prop("hasTrashPermission", allowed.can_trash)
        .prop("id", json!(id))
        .prop("initialData", doc)
        .prop("initialState", Node::object(form?.state))
        .prop("isEditing", true)
        .prop("isLocked", holder.is_locked)
        .prop("mostRecentVersionIsAutosaved", versions.is_autosaved)
        .prop("unpublishedVersionCount", versions.unpublished)
        .prop("versionCount", versions.total)
        .prop("children", ui("EditDepthProvider").children(children));
    Ok(Some(provider.into()))
}

pub(crate) async fn create_first_user(context: &Context) -> Result<Option<Element>> {
    let req = &context.req;
    let slug = req.cms.config.admin.user.as_deref().unwrap_or_default();
    let Some(collection) = req.cms.config.collection(slug) else {
        return Ok(None);
    };
    let all = FieldPermissions {
        create: true,
        read: true,
        update: true,
        validate: true,
        ..FieldPermissions::default()
    };
    let names = collection.fields.iter().filter_map(|field| field.name());
    let fields = names.map(|name| (name.to_owned(), AllOr::Some(all.clone())));
    let permissions = CollectionPermissions {
        create: Permitted::Yes,
        delete: Permitted::Yes,
        fields: Some(AllOr::Some(fields.collect())),
        read: Permitted::Yes,
        read_versions: Permitted::Yes,
        update: Permitted::Yes,
        validate: Permitted::Yes,
        ..CollectionPermissions::default()
    };
    let args = BuildFormState::new()
        .collection_slug(slug)
        .data(Document::new())
        .doc_permissions(permissions.clone())
        .doc_preferences(no_fields())
        .operation("create")
        .render_all_fields(true)
        .skip_validation(true);
    let form = build_form_state::build(req, args).await?;
    let auth = collection.auth.get();
    let with_username = auth.map(|auth| json!(auth.login_with_username));
    let with_username = with_username.filter(|value| !value.is_null() && *value != false);
    let props = component::props([(
        "loginWithUsername",
        with_username.unwrap_or(Value::Null).into(),
    )]);
    let view = panel("CreateFirstUserView")
        .props(props)
        .prop("docPermissions", json!(permissions))
        .prop("docPreferences", no_fields())
        .prop("initialState", Node::object(form.state))
        .prop("userSlug", slug);
    Ok(Some(view))
}
