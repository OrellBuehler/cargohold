use std::sync::Arc;

use cargohold_contracts::{
    AccessArgs, AdminAccessArgs, AfterChangeArgs, AfterDeleteArgs, AfterForgotPasswordArgs,
    AfterLogoutArgs, AfterMeArgs, AfterRefreshArgs, Api, BaseFilterArgs, BeforeChangeArgs,
    BeforeDeleteArgs, BeforeValidateArgs, Cms, ConditionArgs, DefaultValueArgs, Document,
    DocumentRef, EntityConfig, Field, FieldAccessArgs, FieldHookArgs, FieldOperation,
    FilterOptionsArgs, ForgotPassword, GlobalAfterChangeArgs, GlobalBeforeValidateArgs,
    GlobalReadHookArgs, HiddenArgs, I18n, Id, LoginHookArgs, MeResult, Operation, OperationArgs,
    PathSegment, ReadHookArgs, Req, RequestBody, RequestOptions, SanitizedCollection,
    SanitizedGlobal, SlugifyArgs, UrlArgs, User, ValidateArgs, ValidateEvent, Value, now_iso, text,
};
use http::{HeaderMap, HeaderName, HeaderValue};
use serde::de::DeserializeOwned;

use crate::Recording;

pub struct Arguments<'r> {
    pub cms: &'r Cms,
    pub recording: &'r Recording,
    pub req: Req,
    pub started: String,
    fields: Document,
}

pub trait Read: Sized {
    fn read(arguments: &Arguments<'_>) -> Option<Self>;
}

impl<'r> Arguments<'r> {
    pub fn new(cms: &'r Cms, recording: &'r Recording) -> Self {
        let fields = fields(&recording.function, &recording.args);
        let req = match fields.get("req") {
            Some(req) => request(cms, req),
            None => request(cms, recording.args.first().unwrap_or(&Value::Null)),
        };
        let req = match recording.body.clone() {
            Some(body) => req.with(|parts| parts.body = RequestBody::new(body.into())),
            None => req,
        };
        Self {
            cms,
            recording,
            req,
            started: now_iso(),
            fields,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.fields.get(key)
    }

    pub fn after(&self, key: &str) -> Option<Value> {
        let after = self.recording.after.as_ref()?;
        fields(&self.recording.function, after).get(key).cloned()
    }

    fn document(&self, key: &str) -> Option<Document> {
        self.get(key)?.as_object().cloned()
    }

    fn shared(&self, key: &str) -> Option<Arc<Document>> {
        self.document(key).map(Arc::new)
    }

    fn part(&self, key: &str) -> Option<DocumentRef> {
        self.document(key).map(DocumentRef::from)
    }

    fn text(&self, key: &str) -> Option<String> {
        self.get(key)?.as_str().map(Into::into)
    }

    fn number(&self, key: &str) -> Option<i64> {
        self.get(key)?.as_i64()
    }

    fn flag(&self, key: &str) -> bool {
        self.get(key).and_then(Value::as_bool).unwrap_or_default()
    }

    fn id(&self) -> Option<Id> {
        Id::from_value(self.get("id")?)
    }

    fn slug(&self, key: &str) -> Option<&str> {
        self.get(key)?.get("slug")?.as_str()
    }

    fn collection(&self) -> Option<Arc<SanitizedCollection>> {
        let own = self.recording.function.strip_prefix("collections.");
        let own = own.and_then(|name| name.split('.').next());
        let slug = self.slug("collection").or(own)?;
        self.cms.config.collection(slug).cloned()
    }

    fn global(&self) -> Option<Arc<SanitizedGlobal>> {
        let own = self.recording.function.strip_prefix("globals.");
        let own = own.and_then(|name| name.split('.').next());
        let slug = self.slug("global").or(own)?;
        self.cms.config.global(slug).cloned()
    }

    fn entity(&self) -> Option<EntityConfig> {
        match self.global() {
            Some(global) => Some(EntityConfig::Global(global)),
            None => self.collection().map(EntityConfig::Collection),
        }
    }

    fn field(&self) -> Field {
        let name = self.get("field").and_then(|field| field.get("name"));
        text(name.and_then(Value::as_str).unwrap_or_default()).into()
    }

    pub fn path(&self) -> Vec<PathSegment> {
        let parts = self.get("path").and_then(Value::as_array);
        let parts = parts.into_iter().flatten();
        parts
            .map(|part| match part.as_u64() {
                Some(index) => PathSegment::Index(index as usize),
                None => PathSegment::Key(part.as_str().unwrap_or_default().into()),
            })
            .collect()
    }

    fn list<T: DeserializeOwned>(&self, key: &str) -> Vec<T> {
        self.get(key)
            .and_then(|list| serde_json::from_value(list.clone()).ok())
            .unwrap_or_default()
    }

    fn operation(&self) -> Operation {
        operation(self.text("operation").as_deref()).unwrap_or(Operation::Read)
    }

    fn field_operation(&self) -> Option<FieldOperation> {
        Some(match self.get("operation")?.as_str()? {
            "create" => FieldOperation::Create,
            "read" => FieldOperation::Read,
            "update" => FieldOperation::Update,
            "validate" => FieldOperation::Validate,
            _ => return None,
        })
    }
}

fn fields(function: &str, args: &[Value]) -> Document {
    let at = |index: usize| args.get(index).and_then(Value::as_object).cloned();
    let mut fields = Document::new();
    let mut set = |names: &[&str]| {
        for (index, name) in names.iter().enumerate() {
            if let Some(value) = args.get(index)
                && value.get("$undefined").is_none()
            {
                fields.insert((*name).into(), value.clone());
            }
        }
        fields.extend(at(names.len()).unwrap_or_default());
    };
    match function.rsplit('.').next().unwrap_or_default() {
        "condition" => set(&["data", "siblingData"]),
        "preview" => set(&["data"]),
        "validate" if !function.ends_with("access.validate") => set(&["value"]),
        _ => set(&[]),
    }
    fields
}

fn operation(name: Option<&str>) -> Option<Operation> {
    Some(match name? {
        "create" => Operation::Create,
        "delete" => Operation::Delete,
        "read" => Operation::Read,
        "update" => Operation::Update,
        "validate" => Operation::Validate,
        _ => return None,
    })
}

fn headers(value: Option<&Value>) -> HeaderMap {
    value
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| {
            Some((
                HeaderName::try_from(name).ok()?,
                HeaderValue::from_str(value.as_str()?).ok()?,
            ))
        })
        .collect()
}

fn request(cms: &Cms, json: &Value) -> Req {
    let document = |key: &str| json.get(key).and_then(Value::as_object).cloned();
    let word = |key: &str| json.get(key).and_then(Value::as_str);
    cms.request(RequestOptions::default()).with(|parts| {
        parts.api = match word("api") {
            Some("REST") => Api::Rest,
            Some("GraphQL") => Api::GraphQL,
            Some("MCP") => Api::Mcp,
            _ => Api::Local,
        };
        parts.method = word("method")
            .and_then(|method| method.parse().ok())
            .unwrap_or_default();
        parts.uri = word("url")
            .and_then(|url| url.parse().ok())
            .unwrap_or_default();
        parts.headers = Arc::new(headers(json.get("headers")));
        parts.query = Arc::new(document("query").unwrap_or_default());
        parts.route_params = Arc::new(document("routeParams").unwrap_or_default());
        parts.user = document("user").map(User::from);
        parts.locale = word("locale").map(Into::into);
        parts.fallback_locale = json
            .get("fallbackLocale")
            .and_then(|value| serde_json::from_value(value.clone()).ok());
        parts.i18n = cms
            .config
            .i18n
            .language(word("language").unwrap_or(&cms.config.i18n.fallback_language));
        parts.is_file_transform = json.get("fileTransform") == Some(&Value::Bool(true));
        parts.operation = operation(word("operation"));
        parts.transaction = word("transaction").map(Into::into);
        parts
            .context
            .extend(document("context").unwrap_or_default());
        parts.data = json
            .get("data")
            .filter(|data| !data.is_null())
            .cloned()
            .map(Arc::new);
    })
}

macro_rules! read {
    ($($args:ty: |$from:ident| $value:expr;)+) => {
        $(impl Read for $args {
            fn read($from: &Arguments<'_>) -> Option<Self> {
                Some($value)
            }
        })+
    };
}

read! {
    AccessArgs: |from| AccessArgs {
        req: from.req.clone(),
        slug: from.text("slug").or_else(|| Some(from.entity()?.slug().into())).unwrap_or_default(),
        id: from.id(),
        data: from.shared("data"),
        is_reading_static_file: from.flag("isReadingStaticFile"),
    };
    AdminAccessArgs: |from| AdminAccessArgs {
        req: from.req.clone(),
        slug: from.text("slug").or_else(|| Some(from.entity()?.slug().into())).unwrap_or_default(),
    };
    AfterChangeArgs: |from| AfterChangeArgs {
        doc: from.document("doc").unwrap_or_default(),
        data: from.shared("data").unwrap_or_default(),
        previous_doc: from.shared("previousDoc"),
        operation: from.operation(),
        collection: from.collection()?,
        draft: from.flag("draft"),
        override_access: from.flag("overrideAccess"),
        select: None,
        req: from.req.clone(),
    };
    AfterDeleteArgs: |from| AfterDeleteArgs {
        id: from.id()?,
        doc: from.document("doc").unwrap_or_default(),
        collection: from.collection()?,
        req: from.req.clone(),
    };
    AfterForgotPasswordArgs: |from| AfterForgotPasswordArgs {
        args: OperationArgs::from(ForgotPassword::new(from.collection()?.slug.clone(), Document::new())),
        collection: from.collection()?,
        req: from.req.clone(),
    };
    AfterLogoutArgs: |from| AfterLogoutArgs {
        collection: from.collection()?,
        req: from.req.clone(),
    };
    AfterMeArgs: |from| AfterMeArgs {
        response: MeResult::default(),
        collection: from.collection()?,
        req: from.req.clone(),
    };
    AfterRefreshArgs: |from| AfterRefreshArgs {
        exp: from.number("exp").unwrap_or_default(),
        token: from.text("token").unwrap_or_default(),
        collection: from.collection()?,
        req: from.req.clone(),
    };
    BaseFilterArgs: |from| BaseFilterArgs {
        req: from.req.clone(),
        limit: from.number("limit").unwrap_or_default(),
        page: from.number("page").unwrap_or_default(),
        sort: from.text("sort"),
    };
    BeforeChangeArgs: |from| BeforeChangeArgs {
        data: from.document("data").unwrap_or_default(),
        original_doc: from.shared("originalDoc"),
        operation: from.operation(),
        collection: from.collection()?,
        draft: from.flag("draft"),
        override_access: from.flag("overrideAccess"),
        override_lock: from.flag("overrideLock"),
        req: from.req.clone(),
    };
    BeforeDeleteArgs: |from| BeforeDeleteArgs {
        id: from.id()?,
        collection: from.collection()?,
        override_access: from.flag("overrideAccess"),
        override_lock: from.flag("overrideLock"),
        req: from.req.clone(),
    };
    BeforeValidateArgs: |from| BeforeValidateArgs {
        data: from.document("data").unwrap_or_default(),
        original_doc: from.shared("originalDoc"),
        operation: from.operation(),
        collection: from.collection()?,
        draft: from.flag("draft"),
        req: from.req.clone(),
    };
    ConditionArgs: |from| ConditionArgs {
        data: from.shared("data").unwrap_or_default(),
        sibling_data: from.part("siblingData").unwrap_or_else(|| Document::new().into()),
        block_data: from.part("blockData"),
        operation: from.field_operation().unwrap_or(FieldOperation::Read),
        path: from.path(),
        user: from.document("user").map(User::from),
    };
    DefaultValueArgs: |from| DefaultValueArgs {
        req: from.req.clone(),
    };
    Document: |from| from.document("doc").unwrap_or_default();
    FieldAccessArgs: |from| FieldAccessArgs {
        req: from.req.clone(),
        entity: from.entity()?,
        id: from.id(),
        data: from.shared("data"),
        doc: from.shared("doc"),
        sibling_data: from.part("siblingData"),
        block_data: from.part("blockData"),
    };
    FieldHookArgs: |from| FieldHookArgs {
        value: from.get("value").cloned(),
        req: from.req.clone(),
        field: from.field(),
        sibling_fields: Vec::new(),
        entity: from.entity()?,
        operation: from.field_operation(),
        path: from.path(),
        schema_path: from.list("schemaPath"),
        index_path: from.list("indexPath"),
        data: from.shared("data"),
        sibling_data: from.part("siblingData").unwrap_or_else(|| Document::new().into()),
        block_data: from.part("blockData"),
        original_doc: from.shared("originalDoc"),
        sibling_doc_with_locales: from.part("siblingDocWithLocales"),
        previous_doc: from.shared("previousDoc"),
        previous_sibling_doc: from.part("previousSiblingDoc"),
        previous_value: from.get("previousValue").cloned(),
        current_depth: from.number("currentDepth"),
        depth: from.number("depth"),
        draft: from.flag("draft"),
        find_many: from.flag("findMany"),
        override_access: from.flag("overrideAccess"),
        show_hidden_fields: from.flag("showHiddenFields"),
    };
    FilterOptionsArgs: |from| FilterOptionsArgs {
        req: from.req.clone(),
        id: from.id(),
        relation_to: from.text("relationTo"),
        data: from.shared("data").unwrap_or_default(),
        sibling_data: from.part("siblingData").unwrap_or_else(|| Document::new().into()),
        block_data: from.part("blockData"),
    };
    GlobalAfterChangeArgs: |from| GlobalAfterChangeArgs {
        doc: from.document("doc").unwrap_or_default(),
        data: from.shared("data").unwrap_or_default(),
        previous_doc: from.shared("previousDoc"),
        global: from.global()?,
        draft: from.flag("draft"),
        override_access: from.flag("overrideAccess"),
        req: from.req.clone(),
    };
    GlobalBeforeValidateArgs: |from| GlobalBeforeValidateArgs {
        data: from.document("data").unwrap_or_default(),
        original_doc: from.shared("originalDoc"),
        operation: from.operation(),
        global: from.global()?,
        draft: from.flag("draft"),
        override_access: from.flag("overrideAccess"),
        override_lock: from.flag("overrideLock"),
        req: from.req.clone(),
    };
    GlobalReadHookArgs: |from| GlobalReadHookArgs {
        doc: from.document("doc").unwrap_or_default(),
        query: None,
        find_many: from.flag("findMany"),
        global: from.global()?,
        override_access: from.flag("overrideAccess"),
        req: from.req.clone(),
    };
    HeaderMap: |from| headers(from.get("headers").or(from.recording.args.first()));
    HiddenArgs: |from| HiddenArgs {
        user: from.document("user").map(User::from),
    };
    I18n: |from| from.cms.config.i18n.language(
        from.get("i18n")
            .and_then(|i18n| i18n.get("language")?.as_str())
            .unwrap_or(&from.cms.config.i18n.fallback_language),
    );
    LoginHookArgs: |from| LoginHookArgs {
        user: from.document("user").unwrap_or_default(),
        token: from.text("token"),
        collection: from.collection()?,
        req: from.req.clone(),
    };
    ReadHookArgs: |from| ReadHookArgs {
        doc: from.document("doc").unwrap_or_default(),
        query: None,
        find_many: from.flag("findMany"),
        collection: from.collection()?,
        override_access: from.flag("overrideAccess"),
        req: from.req.clone(),
    };
    Req: |from| from.req.clone();
    SlugifyArgs: |from| SlugifyArgs {
        req: from.req.clone(),
        data: from.shared("data").unwrap_or_default(),
        value_to_slugify: from.get("valueToSlugify").cloned(),
    };
    UrlArgs: |from| UrlArgs {
        req: from.req.clone(),
        data: from.shared("data").or_else(|| from.shared("doc")).unwrap_or_default(),
        entity: from.entity()?,
        frontend_url: from.text("frontendURL"),
        token: from.text("token"),
    };
    ValidateArgs: |from| ValidateArgs {
        value: from.get("value").cloned(),
        req: from.req.clone(),
        field: from.field(),
        entity: from.entity(),
        id: from.id(),
        operation: from.field_operation(),
        event: match from.get("event").and_then(Value::as_str) {
            Some("onChange") => Some(ValidateEvent::Change),
            Some("submit") => Some(ValidateEvent::Submit),
            _ => None,
        },
        override_access: from.flag("overrideAccess"),
        path: from.path(),
        previous_value: from.get("previousValue").cloned(),
        preferences: from.shared("preferences"),
        data: from.shared("data").unwrap_or_default(),
        sibling_data: from.part("siblingData").unwrap_or_else(|| Document::new().into()),
        block_data: from.part("blockData"),
    };
}
