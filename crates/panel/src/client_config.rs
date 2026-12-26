use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError, Weak},
};

use cargohold_contracts::{
    BlockRef, Cms, Document, Field, FieldKind, I18n, IdType, Label, Labels, LivePreview, Node, Req,
    SanitizedCollection, SanitizedConfig, SanitizedGlobal, SelectOption, Timezone, Toggle, Value,
    Widget, document, json,
};
use serde::Serialize;

use crate::component;

const SERVER_FIELD: [&str; 14] = [
    "access",
    "admin",
    "blocks",
    "custom",
    "dbName",
    "defaultValue",
    "editor",
    "enumName",
    "fields",
    "filterOptions",
    "graphQL",
    "hooks",
    "jsonSchema",
    "slugify",
];

const SERVER_COLLECTION: [&str; 15] = [
    "access",
    "custom",
    "customIDType",
    "dbName",
    "endpoints",
    "flattenedFields",
    "generateFrontendURL",
    "hooks",
    "indexes",
    "joins",
    "llmInstructions",
    "polymorphicJoins",
    "sanitizedIndexes",
    "select",
    "typescript",
];

const CLIENT_AUTH: [&str; 9] = [
    "cookies",
    "depth",
    "disableLocalStrategy",
    "lockTime",
    "loginWithUsername",
    "maxLoginAttempts",
    "removeTokenFromResponses",
    "tokenExpiration",
    "useAPIKey",
];

const SERVER_ADMIN: [&str; 5] = [
    "baseFilter",
    "baseListFilter",
    "components",
    "formatDocURL",
    "hidden",
];

const SERVER_UPLOAD: [&str; 6] = [
    "admin",
    "adminThumbnail",
    "externalFileHeaderFilter",
    "handlers",
    "modifyResponseHeaders",
    "variantOwners",
];

type Cached = HashMap<String, (Weak<SanitizedConfig>, Arc<Value>)>;

#[derive(Default)]
pub(crate) struct ClientConfigs(Mutex<Cached>);

impl ClientConfigs {
    pub(crate) fn full(&self, cms: &Cms, i18n: &I18n) -> Arc<Value> {
        let config = &cms.config;
        let mut cached = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((source, client)) = cached.get(&*i18n.language)
            && source.ptr_eq(&Arc::downgrade(config))
        {
            return client.clone();
        }
        let client = Client {
            i18n,
            id_type: cms.db.default_id_type(),
        };
        let client = Arc::new(client.config(config));
        let entry = (Arc::downgrade(config), client.clone());
        cached.insert(i18n.language.to_string(), entry);
        client
    }

    pub(crate) fn for_user(&self, req: &Req) -> Value {
        let full = self.full(&req.cms, &req.i18n);
        if req.user.is_some() {
            return Value::clone(&full);
        }
        let slug = &full["admin"]["user"];
        let mut collections = full["collections"].as_array().into_iter().flatten();
        let users = collections.find(|collection| collection["slug"] == *slug);
        json!({
            "admin": { "routes": full["admin"]["routes"], "user": slug },
            "collections": users.map(|users| json!([{ "slug": slug, "auth": users["auth"] }])),
            "cookiePrefix": full["cookiePrefix"],
            "globals": [],
            "routes": full["routes"],
            "serverURL": full["serverURL"],
            "unauthenticated": true,
        })
    }
}

pub(crate) fn object(value: impl Serialize) -> Document {
    match json!(value) {
        Value::Object(object) => object,
        _ => Document::new(),
    }
}

fn without(value: impl Serialize, keys: &[&str]) -> Document {
    let mut object = object(value);
    object.retain(|key, value| !keys.contains(&key.as_str()) && value.get("$function").is_none());
    object
}

pub(crate) fn static_label(label: &Label, i18n: &I18n) -> Value {
    match label {
        Label::Function(function) => function.call(i18n.clone()).into(),
        Label::Element(element) => json!(element),
        label => json!(label),
    }
}

fn single_sort(client: &mut Document) {
    if let Some(sort) = client.get_mut("defaultSort")
        && let Some([key]) = sort.as_array().map(Vec::as_slice)
    {
        *sort = key.clone();
    }
}

pub(crate) struct Client<'a> {
    i18n: &'a I18n,
    id_type: IdType,
}

pub(crate) type JoinTargets = Vec<(Field, Field)>;

pub(crate) fn join_targets(collection: &SanitizedCollection) -> JoinTargets {
    let joins = collection.joins.values().flatten();
    joins
        .chain(&collection.polymorphic_joins)
        .filter_map(|join| Some((join.field.clone(), join.target_field.clone()?)))
        .collect()
}

impl<'a> Client<'a> {
    pub(crate) fn of(req: &'a Req) -> Self {
        Self {
            i18n: &req.i18n,
            id_type: req.cms.db.default_id_type(),
        }
    }

    fn config(&self, config: &SanitizedConfig) -> Value {
        let admin = &config.admin;
        let mut client_admin = document! {
            "autoRefresh": admin.auto_refresh,
            "avatar": admin.avatar,
            "constrainWidth": admin.constrain_width,
            "custom": admin.custom,
            "dashboard": { "widgets": admin.dashboard.widgets.iter().map(|widget| self.widget(widget)).collect::<Vec<_>>() },
            "dateFormat": admin.date_format,
            "meta": admin.meta,
            "routes": admin.routes,
            "theme": admin.theme,
            "timezones": admin.timezones,
            "toast": admin.toast,
            "user": admin.user,
        };
        if let Toggle::Enabled(auto_login) = &admin.auto_login {
            let auto_login = without(auto_login, &["password"]);
            client_admin.insert("autoLogin".into(), auto_login.into());
        }
        if let Some(preview) = &admin.live_preview {
            let preview = json!({
                "breakpoints": preview.breakpoints,
                "collections": preview.collections,
                "globals": preview.globals,
            });
            client_admin.insert("livePreview".into(), preview);
        }
        let blocks: Vec<_> = config
            .blocks
            .iter()
            .map(|block| self.block(block))
            .collect();
        let blocks_map: Document = config
            .blocks
            .iter()
            .zip(&blocks)
            .map(|(block, client)| (block.slug.clone(), client.clone()))
            .collect();
        let collections = config.collections.iter();
        let globals = config.globals.iter();
        let mut client = document! {
            "admin": client_admin,
            "blocks": blocks,
            "blocksMap": blocks_map,
            "collections": collections.map(|collection| self.collection(collection)).collect::<Vec<_>>(),
            "cookiePrefix": config.cookie_prefix,
            "defaultDepth": config.default_depth,
            "defaultMaxTextLength": config.default_max_text_length,
            "globals": globals.map(|global| self.global(global)).collect::<Vec<_>>(),
            "maxDepth": config.max_depth,
            "routes": config.routes,
            "serverURL": config.server_url,
            "telemetry": false,
        };
        if let Some(localization) = &config.localization {
            let locales = &localization.locales;
            let codes: Vec<_> = locales.iter().map(|locale| &locale.code).collect();
            let localization = json!({
                "defaultLocale": localization.default_locale,
                "fallback": localization.fallback,
                "localeCodes": codes,
                "locales": locales,
            });
            client.insert("localization".into(), localization);
        }
        client.into()
    }

    fn label(&self, label: &Label) -> Value {
        static_label(label, self.i18n)
    }

    fn labels(&self, labels: &Labels) -> Value {
        json!({ "plural": self.label(&labels.plural), "singular": self.label(&labels.singular) })
    }

    fn widget(&self, widget: &Widget) -> Value {
        let mut client = without(widget, &["Component", "fields", "label"]);
        if !widget.fields.is_empty() {
            client.insert("fields".into(), self.fields_with_id(&widget.fields, &[]));
        }
        if let Some(label) = &widget.label {
            client.insert("label".into(), self.label(label));
        }
        client.into()
    }

    fn collection(&self, collection: &SanitizedCollection) -> Value {
        let mut client = without(collection, &SERVER_COLLECTION);
        single_sort(&mut client);
        let mut admin = without(&collection.admin, &SERVER_ADMIN);
        self.finish_admin(
            &mut admin,
            collection.admin.description.as_ref(),
            collection.admin.live_preview.as_ref(),
            collection.admin.preview.is_some(),
        );
        client.insert("admin".into(), admin.into());
        if let Toggle::Enabled(auth) = &collection.auth {
            let mut client_auth = object(auth);
            client_auth.retain(|name, _| CLIENT_AUTH.contains(&name.as_str()));
            let interval = auth.forgot_password.min_request_interval;
            client_auth.insert(
                "forgotPassword".into(),
                json!({ "minRequestInterval": interval }),
            );
            if auth.verify.is_enabled() {
                client_auth.insert("verify".into(), true.into());
            }
            client.insert("auth".into(), client_auth.into());
        }
        client.insert(
            "fields".into(),
            self.fields_with_id(&collection.fields, &join_targets(collection)),
        );
        let hierarchy = match &collection.hierarchy {
            Toggle::Enabled(hierarchy) => without(hierarchy, &["slugify"]).into(),
            _ => false.into(),
        };
        client.insert("hierarchy".into(), hierarchy);
        if let Some(labels) = &collection.labels {
            client.insert("labels".into(), self.labels(labels));
        }
        if let Toggle::Enabled(upload) = &collection.upload {
            let mut client_upload = without(upload, &SERVER_UPLOAD);
            let variants = upload.variants.iter();
            let variants: Vec<_> = variants.map(|variant| without(variant, &[])).collect();
            if !variants.is_empty() {
                client_upload.insert("variants".into(), json!(variants));
            }
            let instructions = upload.upload_instructions.as_ref();
            let instructions = json!({
                "supportsSegmentedUploads":
                    instructions.is_some_and(|instructions| instructions.segments.is_some()),
                "useInAdmin": instructions.is_some_and(|instructions| instructions.use_in_admin),
            });
            client_upload.insert("uploadInstructions".into(), instructions);
            client.insert("upload".into(), client_upload.into());
        }
        client.insert("_sanitized".into(), true.into());
        client.into()
    }

    fn global(&self, global: &SanitizedGlobal) -> Value {
        let mut client = without(global, &SERVER_COLLECTION);
        let mut admin = without(&global.admin, &SERVER_ADMIN);
        self.finish_admin(
            &mut admin,
            global.admin.description.as_ref(),
            global.admin.live_preview.as_ref(),
            global.admin.preview.is_some(),
        );
        client.insert("admin".into(), admin.into());
        client.insert("fields".into(), self.fields_with_id(&global.fields, &[]));
        if let Some(label) = &global.label {
            client.insert("label".into(), self.label(label));
        }
        client.insert("_sanitized".into(), true.into());
        client.into()
    }

    fn finish_admin(
        &self,
        admin: &mut Document,
        description: Option<&Label>,
        live_preview: Option<&LivePreview>,
        has_preview: bool,
    ) {
        if let Some(description) = description {
            admin.insert("description".into(), self.label(description));
        }
        if let Some(group) = admin.get("group")
            && group.is_null()
        {
            admin.shift_remove("group");
        }
        if let Some(preview) = live_preview {
            let preview = json!({ "breakpoints": preview.breakpoints });
            admin.insert("livePreview".into(), preview);
        }
        if has_preview {
            admin.insert("preview".into(), true.into());
        }
    }

    fn fields_with_id(&self, fields: &[Field], joins: &[(Field, Field)]) -> Value {
        let mut client = self.fields(fields, joins);
        if !has_id(fields) {
            client.push(json!({
                "name": "id",
                "type": self.id_type,
                "admin": {
                    "description": "The unique identifier for this document",
                    "disabled": { "bulkEdit": true },
                    "hidden": true,
                },
                "hidden": true,
                "label": "ID",
            }));
        }
        client.into()
    }

    fn fields(&self, fields: &[Field], joins: &[(Field, Field)]) -> Vec<Value> {
        let fields = fields.iter();
        fields.map(|field| self.field(field, joins)).collect()
    }

    pub(crate) fn field(&self, field: &Field, joins: &[(Field, Field)]) -> Value {
        let mut client = without(field, &SERVER_FIELD);
        let is_tab = matches!(field.kind, FieldKind::Tab(_));
        let mut admin = without(&field.admin, &["components", "condition"]);
        if admin.get("disabled") == Some(&json!({})) {
            admin.insert("disabled".into(), true.into());
        }
        match &field.admin.description {
            Some(Label::Function(_)) if !is_tab => {}
            Some(description) => {
                admin.insert("description".into(), self.label(description));
            }
            None => {}
        }
        if !is_tab || !admin.is_empty() {
            client.insert("admin".into(), admin.into());
        }
        if let Some(label) = &field.label {
            client.insert("label".into(), self.label(label));
        }
        let labels = match &field.kind {
            FieldKind::Array(kind) => kind.labels.as_ref(),
            FieldKind::Blocks(kind) => kind.labels.as_ref(),
            _ => None,
        };
        if let Some(labels) = labels {
            client.insert("labels".into(), self.labels(labels));
        }
        match &field.kind {
            FieldKind::Array(kind) => {
                client.insert("fields".into(), self.fields_with_id(&kind.fields, joins));
            }
            FieldKind::Collapsible(_) | FieldKind::Group(_) | FieldKind::Row(_) => {
                client.insert("fields".into(), self.fields(field.fields(), joins).into());
            }
            FieldKind::Tab(kind) => {
                client.shift_remove("type");
                if let Some(description) = &kind.description {
                    client.insert("description".into(), self.label(description));
                }
                client.insert("fields".into(), self.fields(&kind.fields, joins).into());
            }
            FieldKind::Tabs(kind) => {
                client.insert("tabs".into(), self.fields(&kind.tabs, joins).into());
            }
            FieldKind::Blocks(kind) => {
                let blocks = kind.blocks.iter().map(|block| match block {
                    BlockRef::Slug(slug) => slug.as_str().into(),
                    BlockRef::Block(block) => self.block(block),
                });
                client.insert("blocks".into(), blocks.collect());
            }
            FieldKind::Date(kind) => {
                if let Some(Timezone::Config(timezone)) = &kind.timezone {
                    client.insert("timezone".into(), without(timezone, &["override"]).into());
                }
            }
            FieldKind::Join(_) => {
                single_sort(&mut client);
                let target = joins.iter().find(|(join, _)| join.same_as(field));
                let relation_to = target.and_then(|(_, target)| target.relation_to());
                let mut target = Document::new();
                if let Some(relation_to) = relation_to {
                    target.insert("relationTo".into(), json!(relation_to));
                }
                client.insert("targetField".into(), target.into());
            }
            FieldKind::Radio(kind) => {
                client.insert("options".into(), self.options(&kind.options));
            }
            FieldKind::Select(kind) => {
                client.insert("options".into(), self.options(&kind.options));
            }
            _ => {}
        }
        client.into()
    }

    pub(crate) fn options(&self, options: &[SelectOption]) -> Value {
        let options = options.iter().map(|option| match option {
            SelectOption::Value(value) => value.as_str().into(),
            SelectOption::Labeled { label, value } => {
                json!({ "label": self.label(label), "value": value })
            }
        });
        options.collect()
    }

    fn block(&self, block: &cargohold_contracts::Block) -> Value {
        let mut client = document! { "slug": block.slug };
        if let Some(text) = &block.image_alt_text {
            client.insert("imageAltText".into(), text.as_str().into());
        }
        if let Some(url) = &block.image_url {
            client.insert("imageURL".into(), url.as_str().into());
        }
        if let Some(admin) = &block.admin {
            let mut client_admin = without(admin, &["components", "group", "jsx"]);
            if let Some(group) = &admin.group {
                client_admin.insert("group".into(), self.label(group));
            }
            client.insert("admin".into(), client_admin.into());
            if let Some(jsx) = admin.jsx.as_ref().and_then(component::name) {
                client.insert("jsx".into(), json!(Node::reference(&jsx)));
            }
        }
        if let Some(labels) = &block.labels {
            client.insert("labels".into(), self.labels(labels));
        }
        client.insert("fields".into(), self.fields_with_id(&block.fields, &[]));
        client.into()
    }
}

fn has_id(fields: &[Field]) -> bool {
    fields.iter().any(|field| match &field.kind {
        FieldKind::Row(_) | FieldKind::Collapsible(_) | FieldKind::Tabs(_) => {
            has_id(field.fields())
        }
        FieldKind::Group(_) | FieldKind::Tab(_) if field.name().is_none() => has_id(field.fields()),
        _ => field.affects_data() && field.name() == Some("id"),
    })
}
