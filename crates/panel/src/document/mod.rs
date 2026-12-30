pub(crate) mod permissions;
pub(crate) mod slots;
pub(crate) mod state;
mod tabs;
mod versions;
mod view;

use std::sync::Arc;

use cargohold_contracts::{
    BuildFormState, Create, Document, EntityConfig, Error, FallbackLocale, FindById, FindGlobal,
    Id, Node, Permissions, PreviewUrl, RenderDocument, RenderDocumentResult, RenderDocumentSlots,
    Req, Result, Select, Value, VisibleEntities, json,
};
use http::StatusCode;
use tracing::error;

use crate::{
    build_form_state,
    component::{self, Props, panel, ui},
    context::Context,
    document::{
        permissions::{is_permitted, permissions},
        state::{drafts, is_scheduled, lock_holder, versions},
        versions::Versions,
        view::View,
    },
    entity::{self, collection, global, has_drafts},
    join::both,
    page::visible_entities,
    preferences,
    preview::{Preview, is_preview_enabled, live_preview},
    url,
};

pub(crate) struct DocumentPage<'a> {
    pub(crate) req: Req,
    pub(crate) permissions: &'a Permissions,
    pub(crate) entity: EntityConfig,
    pub(crate) id: Option<Id>,
    pub(crate) segments: &'a [String],
    pub(crate) visible: Option<&'a VisibleEntities>,
    pub(crate) view_type: &'a str,
    pub(crate) sub_view: Option<&'a str>,
    pub(crate) search_params: &'a Document,
    pub(crate) options: RenderDocument,
}

pub(crate) enum Outcome {
    View { data: Option<Document>, node: Node },
    Redirect(String),
    NotFound,
}

impl DocumentPage<'_> {
    async fn data(&self) -> Option<Document> {
        let operations = &self.req.cms.operations;
        let found = match (&self.entity, &self.id) {
            (EntityConfig::Collection(collection), Some(id)) => {
                let is_trash = self
                    .segments
                    .get(2)
                    .is_some_and(|segment| segment == "trash")
                    && self.segments.len() > 3;
                let find = FindById::new(collection.slug.as_str(), id.clone())
                    .depth(0)
                    .draft(true)
                    .trash(is_trash);
                operations.read.find_by_id(self.req.clone(), find).await
            }
            (EntityConfig::Global(global), _) => {
                let find = FindGlobal::new(global.slug.as_str()).depth(0).draft(true);
                operations.globals.find_global(self.req.clone(), find).await
            }
            (EntityConfig::Collection(_), None) => Ok(self.options.initial_data.clone()),
        };
        found.unwrap_or_else(|error| {
            if error.status != StatusCode::NOT_FOUND {
                error!("the document could not be read: {error}");
            }
            None
        })
    }

    fn is_visible(&self) -> bool {
        let Some(visible) = self.visible else {
            return true;
        };
        match &self.entity {
            EntityConfig::Collection(collection) => visible.collections.contains(&collection.slug),
            EntityConfig::Global(global) => visible.globals.contains(&global.slug),
        }
    }

    fn api_url(&self) -> String {
        let mut query = Vec::new();
        if has_drafts(&self.entity) {
            query.push("draft=true".to_owned());
        }
        if let Some(locale) = &self.req.locale {
            query.push(format!("locale={}", url::encode(locale.as_str())));
        }
        let query = query.join("&");
        let slug = self.entity.slug();
        let path = match (&self.entity, &self.id) {
            (EntityConfig::Global(_), _) => format!("/{slug}?{query}"),
            (_, Some(id)) => format!("/{slug}/{id}?{query}"),
            (_, None) => format!("/{slug}/undefined?{query}"),
        };
        url::api(&self.req.cms.config, &path)
    }

    async fn preferences(&self) -> Result<(Document, Document)> {
        let slug = self.entity.slug();
        let (doc_key, entity_key) = match (&self.entity, &self.id) {
            (EntityConfig::Global(_), _) => (format!("global-{slug}"), format!("global-{slug}")),
            (_, Some(id)) => (
                format!("collection-{slug}-{id}"),
                format!("collection-{slug}"),
            ),
            (_, None) => (String::new(), format!("collection-{slug}")),
        };
        let stored = preferences::load(&self.req, &[&doc_key, &entity_key]).await?;
        let value = |key: &str| stored.get(key).and_then(Value::as_object).cloned();
        let doc =
            value(&doc_key).unwrap_or_else(|| Document::from_iter([("fields".into(), json!({}))]));
        Ok((doc, value(&entity_key).unwrap_or_default()))
    }

    async fn create_autosaved(&self) -> Result<Document> {
        let slug = self.entity.slug();
        let data = self.options.initial_data.clone().unwrap_or_default();
        let create = Create::new(slug, data).depth(0).draft(true);
        self.req
            .cms
            .operations
            .write
            .create(self.req.clone(), create)
            .await
    }

    pub(crate) async fn render(mut self) -> Result<Outcome> {
        let config = self.req.cms.config.clone();
        let is_collection = collection(&self.entity).is_some();
        let slug = self.entity.slug().to_owned();
        let mut doc = self.data().await;
        let is_update = !is_collection || self.id.is_some();
        if doc.is_none() && is_update {
            let Some(id) = self.id.as_ref().filter(|_| is_collection) else {
                return Ok(Outcome::NotFound);
            };
            let id = url::encode(&id.to_string());
            let list = format!("/collections/{slug}?notFound={id}");
            return Ok(Outcome::Redirect(url::admin(&config, &list)));
        }
        if !self.is_visible() {
            return Ok(Outcome::NotFound);
        }
        let deleted_at = doc.as_ref().and_then(|doc| doc.get("deletedAt"));
        let is_trashed = deleted_at.is_some_and(Value::is_string);

        let req = &self.req;
        let id = self.id.as_ref();
        let (stored, (allowed, holder)) = both(
            self.preferences(),
            both(
                permissions(req, &self.entity, id, doc.as_ref()),
                lock_holder(req, &self.entity, id),
            ),
        )
        .await;
        let (doc_preferences, entity_preferences) = stored?;
        let holder = holder?;
        let root_override = view::root_override(&self.entity);
        let view = match (&root_override, &allowed.document) {
            (Some(custom), _) => View::Custom(custom.clone(), Box::new(View::Default)),
            (None, Some(document)) if is_permitted(&document.read) => {
                view::view(&config, &self.entity, self.segments, document)
            }
            _ => return Ok(Outcome::NotFound),
        };

        let mut args = BuildFormState::new();
        if is_collection {
            args.collection_slug = Some(slug.clone());
        } else {
            args.global_slug = Some(slug.clone());
        }
        args.data = Some(doc.clone().unwrap_or_default());
        args.doc_permissions.clone_from(&allowed.document);
        args.doc_preferences = Some(doc_preferences);
        args.id.clone_from(&self.id);
        args.operation = Some(if is_update { "update" } else { "create" }.into());
        args.read_only = is_trashed || holder.is_locked;
        args.render_all_fields = true;
        args.skip_validation = true;
        let record = async {
            if let (true, Some(id), false) = (is_collection, id, is_trashed) {
                preferences::record_viewed(req, &slug, id).await;
            }
        };
        let (((), versions), (form, is_scheduled)) = both(
            both(
                record,
                versions(
                    req,
                    &self.entity,
                    id,
                    doc.as_ref(),
                    allowed.document.as_ref(),
                ),
            ),
            both(
                build_form_state::build(req, args),
                is_scheduled(req, &self.entity, id, allowed.can_publish),
            ),
        )
        .await;
        let versions = versions?;
        let form_state = Node::object(form?.state);

        let is_autosaved = drafts(&self.entity).is_some_and(|drafts| {
            drafts.autosave.is_enabled() && !(is_collection && drafts.validate)
        });
        if allowed.can_save && is_autosaved && !is_update {
            let created = self.create_autosaved().await?;
            let Some(id) = created.get("id").and_then(Id::from_value) else {
                return Ok(Outcome::NotFound);
            };
            if self.options.drawer_slug.is_none()
                && self.options.redirect_after_create != Some(false)
            {
                let path = format!("/collections/{slug}/{id}");
                return Ok(Outcome::Redirect(url::admin(&config, &path)));
            }
            self.id = Some(id);
            doc = Some(created);
        }

        let req = &self.req;
        let id = self.id.as_ref();
        let slots = slots::slots(
            req,
            &self.entity,
            id,
            doc.as_ref(),
            allowed.can_save,
            self.permissions,
        )
        .await;
        let has_header = root_override.is_none()
            && !matches!(view, View::Unauthorized)
            && self.options.drawer_slug.is_none();
        let header = has_header.then(|| {
            let mut header = panel("DocumentHeader");
            if let Some(description) = slots.get("Description") {
                header = header.prop("AfterHeader", description.clone());
            }
            let tabs = tabs::tabs(req, &self.entity, self.permissions);
            header.prop("tabs", tabs)
        });

        let preview = Preview {
            req,
            entity: &self.entity,
            data: Arc::new(doc.clone().unwrap_or_default()),
        };
        let frontend_url = preview.frontend_url().await;
        let live = live_preview(req, &self.entity);
        let live_url = match live.as_ref().and_then(|live| live.url.as_ref()) {
            Some(PreviewUrl::Url(url)) => Some(url.clone()),
            Some(PreviewUrl::Function(_)) if is_update => {
                preview.live_preview_url(frontend_url.clone()).await
            }
            _ => None,
        };
        let preview_url = if is_update {
            preview.preview_url(frontend_url.clone()).await
        } else {
            None
        };
        let is_open = match entity_preferences.get("editViewType") {
            Some(view) => view == "live-preview",
            None => live.as_ref().is_some_and(|live| live.open_by_default),
        };
        let url_type = match live.as_ref().and_then(|live| live.url.as_ref()) {
            Some(PreviewUrl::Url(_)) => "string",
            Some(PreviewUrl::Function(_)) => "function",
            None => "undefined",
        };
        let has_live_url = live_url.as_ref().is_some_and(|url| !url.is_empty());

        let has_published = versions.has_published;
        let Some(content) = self
            .content(view, slots, &form_state, has_published)
            .await?
        else {
            return Ok(Outcome::NotFound);
        };
        let mut live_provider = ui("LivePreviewProvider")
            .prop("isLivePreviewing", is_open && has_live_url)
            .prop("isPreviewEnabled", is_preview_enabled(&self.entity))
            .prop("typeofLivePreviewURL", url_type);
        if let Some(live) = &live {
            live_provider = live_provider
                .prop("breakpoints", json!(live.breakpoints))
                .prop("isLivePreviewEnabled", is_update);
        }
        if let Some(url) = live_url {
            live_provider = live_provider.prop("url", url);
        }
        if let Some(url) = preview_url {
            live_provider = live_provider.prop("previewURL", url);
        }
        let hydrate = ui("HydrateAuthProvider").prop("permissions", json!(self.permissions));
        let depth = ui("EditDepthProvider").prop("children", content);
        let children = [
            header.map_or(Node::from(false), Node::from),
            hydrate.into(),
            depth.into(),
        ];
        let live_provider = live_provider.children(children);

        let options = &self.options;
        let is_editing = !is_collection || id.is_some();
        let props = component::props([
            (
                "collectionSlug",
                json!(collection(&self.entity).map(|own| &own.slug)).into(),
            ),
            ("currentEditor", holder.editor.unwrap_or_default().into()),
            ("docPermissions", json!(allowed.document).into()),
            (
                "globalSlug",
                json!(global(&self.entity).map(|own| &own.slug)).into(),
            ),
            ("id", json!(id).into()),
            ("lastUpdateTime", json!(holder.last_update).into()),
            (
                "redirectAfterCreate",
                json!(options.redirect_after_create).into(),
            ),
            (
                "redirectAfterDelete",
                json!(options.redirect_after_delete).into(),
            ),
            (
                "redirectAfterDuplicate",
                json!(options.redirect_after_duplicate).into(),
            ),
            (
                "redirectAfterRestore",
                json!(options.redirect_after_restore).into(),
            ),
        ]);
        let mut provider = ui("DocumentInfoProvider")
            .props(props)
            .prop("apiURL", self.api_url())
            .prop("disableActions", options.disable_actions)
            .prop("frontendURL", json!(frontend_url))
            .prop("hasDeletePermission", allowed.can_delete)
            .prop("hasPublishedDoc", versions.has_published)
            .prop("hasPublishPermission", allowed.can_publish)
            .prop("hasSavePermission", allowed.can_save)
            .prop("hasScheduledPublish", is_scheduled)
            .prop("hasTrashPermission", allowed.can_trash)
            .prop("initialData", json!(doc))
            .prop("initialState", form_state)
            .prop("isEditing", is_editing)
            .prop("isLocked", holder.is_locked)
            .prop("isTrashed", is_trashed)
            .prop("mostRecentVersionIsAutosaved", versions.is_autosaved)
            .prop("unpublishedVersionCount", versions.unpublished)
            .prop("versionCount", versions.total)
            .prop("children", live_provider);
        provider.key = req.locale.as_ref().map(|locale| locale.as_str().into());
        Ok(Outcome::View {
            data: doc,
            node: provider.into(),
        })
    }

    async fn content(
        &self,
        view: View,
        slots: Props,
        form_state: &Node,
        has_published: bool,
    ) -> Result<Option<Node>> {
        let props = || {
            let mut props = slots.clone();
            if let Some(sub_view) = self.sub_view {
                props.insert("documentSubViewType".into(), sub_view.into());
            }
            props.insert("viewType".into(), self.view_type.into());
            props
        };
        let versions = Versions {
            req: &self.req,
            entity: &self.entity,
            id: self.id.as_ref(),
            has_published,
        };
        Ok(Some(match view {
            View::Default => ui("DefaultEditView").props(props()).into(),
            View::Custom(custom, standard) => {
                let standard = self.content(*standard, slots.clone(), form_state, has_published);
                let standard = Box::pin(standard).await?.unwrap_or_default();
                let mut props = props();
                props.insert("formState".into(), form_state.clone());
                component::node_or(&custom, &props, standard)
            }
            View::Api => ui("APIViewClient").into(),
            View::Unauthorized => panel("UnauthorizedView").prop("withGutter", true).into(),
            View::Versions => {
                let settings = self.options.versions.as_ref();
                let in_drawer = settings
                    .and_then(|settings| settings.get("useVersionDrawerCreatedAtCell"))
                    .is_some_and(|is_wanted| *is_wanted == true);
                return Ok(versions.list(self.search_params, in_drawer).await);
            }
            View::Version => {
                let id = self.segments.last().map_or("", String::as_str);
                return versions.compare(self.search_params, id).await;
            }
            View::Missing => ui("NotFoundClient").into(),
        }))
    }
}

fn entity_of(req: &Req, slug: &str) -> Result<EntityConfig> {
    if req.cms.config.collection(slug).is_some() {
        entity::find(req, Some(slug), None)
    } else {
        entity::find(req, None, Some(slug))
    }
}

pub(crate) async fn render_document(context: &Context, args: RenderDocument) -> Result<Value> {
    let req = context
        .req
        .with(|parts| parts.fallback_locale = Some(FallbackLocale::Disabled));
    let entity = entity_of(&req, &args.collection_slug)?;
    let preferences = match &args.doc_id {
        Some(id) => {
            let key = format!("{}-edit-{id}", args.collection_slug);
            preferences::get(&req, &key).await?
        }
        None => None,
    };
    let segments = args.params_override.as_ref().and_then(|params| {
        let segments = params.get("segments")?.as_array()?.iter();
        Some(segments.map(cargohold_fields::js::to_text).collect())
    });
    let segments: Vec<String> = segments.unwrap_or_else(|| {
        let id = args.doc_id.as_ref().map(Id::to_string);
        let id = id.unwrap_or_else(|| "undefined".into());
        vec!["collections".into(), args.collection_slug.clone(), id]
    });
    let visible = visible_entities(&req);
    let search_params = args.search_params.clone();
    let page = DocumentPage {
        permissions: &context.permissions,
        entity,
        id: args.doc_id.clone(),
        segments: &segments,
        visible: (!args.override_entity_visibility).then_some(&visible),
        view_type: "document",
        sub_view: Some("default"),
        search_params: &search_params,
        options: args,
        req,
    };
    let locale = page.req.locale.clone();
    let Outcome::View { data, node } = page.render().await? else {
        return Err(Error::not_found(&context.req.i18n));
    };
    let mut provider = ui("PageLocaleProvider").prop("children", node);
    if let Some(locale) = locale {
        provider = provider.prop("locale", locale.as_str());
    }
    Ok(json!(RenderDocumentResult {
        data,
        document: provider.into(),
        preferences: preferences.and_then(|value| value.as_object().cloned()),
    }))
}

pub(crate) async fn render_slots(context: &Context, args: RenderDocumentSlots) -> Result<Value> {
    let req = &context.req;
    let Some(collection) = req.cms.config.collection(&args.collection_slug).cloned() else {
        let message = req.t("error:incorrectCollection");
        return Err(Error::api(message, StatusCode::INTERNAL_SERVER_ERROR));
    };
    let has_upload = collection.upload.is_enabled();
    let entity = EntityConfig::Collection(collection);
    let id = args.id.as_ref();
    let allowed = permissions(req, &entity, id, None).await;
    let doc = match id {
        Some(id) if has_upload => {
            let select = ["filename", "filesize", "height", "mimeType", "url", "width"];
            let find = FindById::new(args.collection_slug.as_str(), id.clone())
                .depth(0)
                .select(Select::include(select));
            let read = &req.cms.operations.read;
            read.find_by_id(req.clone(), find).await?
        }
        _ => None,
    };
    let slots = slots::slots(
        req,
        &entity,
        id,
        doc.as_ref(),
        allowed.can_save,
        &context.permissions,
    )
    .await;
    Ok(json!(slots))
}
