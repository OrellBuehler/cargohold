use std::{fmt, ops::Deref, sync::Arc};

use http::Extensions;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize, Serializer};

use crate::{
    Access, AccessArgs, AfterErrorArgs, AfterErrorResult, Block, Cms, Collection, CollectionAccess,
    Command, Component, ComponentData, ComponentDataArgs, Db, Document, Editor, Email, Endpoint,
    Field, Function, Global, GlobalAccess, Hook, I18n, IntoFunction, Jobs, Kv, Label, Labels,
    Language, LivePreview, Req, SanitizedConfig, SelectOption, Storage, SyncFunction,
    TimezoneOption, Toggle, UploadTransformer, Value, collection::set_component, function::outputs,
    macros::model, toggle::toggles,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    #[serde(flatten)]
    pub settings: Settings,
    pub db: Db,
    #[serde(default)]
    pub collections: Vec<Collection>,
    #[serde(default)]
    pub globals: Vec<Global>,
    #[serde(default)]
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub plugins: Vec<Plugin>,
}

impl Config {
    pub fn new(secret: impl Into<String>, db: impl Into<Db>) -> Self {
        Self {
            settings: Settings {
                secret: Secret(secret.into()),
                ..Settings::default()
            },
            db: db.into(),
            collections: Vec::new(),
            globals: Vec::new(),
            blocks: Vec::new(),
            plugins: Vec::new(),
        }
    }

    pub fn db(mut self, db: impl Into<Db>) -> Self {
        self.db = db.into();
        self
    }

    pub fn collection(mut self, collection: Collection) -> Self {
        self.collections.push(collection);
        self
    }

    pub fn collections(mut self, collections: impl IntoIterator<Item = Collection>) -> Self {
        self.collections.extend(collections);
        self
    }

    pub fn global(mut self, global: Global) -> Self {
        self.globals.push(global);
        self
    }

    pub fn globals(mut self, globals: impl IntoIterator<Item = Global>) -> Self {
        self.globals.extend(globals);
        self
    }

    pub fn block(mut self, block: Block) -> Self {
        self.blocks.push(block);
        self
    }

    pub fn plugin(mut self, plugin: Plugin) -> Self {
        self.plugins.push(plugin);
        self
    }

    pub fn plugin_options<T: Clone + Send + Sync + 'static>(&self) -> Option<&T> {
        let mut plugins = self.plugins.iter();
        plugins.find_map(|plugin| plugin.typed_options.get::<T>())
    }

    pub fn plugin_options_mut<T: Clone + Send + Sync + 'static>(&mut self) -> Option<&mut T> {
        let mut plugins = self.plugins.iter_mut();
        plugins.find_map(|plugin| plugin.typed_options.get_mut::<T>())
    }

    pub fn command(mut self, name: impl Into<String>, command: Command) -> Self {
        self.settings.commands.insert(name.into(), Some(command));
        self
    }

    pub fn without_command(mut self, name: impl Into<String>) -> Self {
        self.settings.commands.insert(name.into(), None);
        self
    }

    pub fn endpoint(mut self, endpoint: Endpoint) -> Self {
        self.settings.endpoints.push(endpoint);
        self
    }

    pub fn after_error<M>(
        mut self,
        hook: impl IntoFunction<AfterErrorArgs, Option<AfterErrorResult>, M>,
    ) -> Self {
        self.settings.hooks.after_error.push(hook.into_function());
        self
    }

    pub fn after_init<M>(mut self, hook: impl IntoFunction<Cms, (), M>) -> Self {
        self.settings.hooks.after_init.push(hook.into_function());
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plugin {
    pub apply: Function<Config, Config>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    pub order: i64,
    #[serde(skip_serializing_if = "Document::is_empty")]
    pub options: Document,
    #[serde(skip)]
    typed_options: Extensions,
}

impl Plugin {
    pub fn new<M>(apply: impl IntoFunction<Config, Config, M>) -> Self {
        Self {
            apply: apply.into_function(),
            slug: None,
            order: 0,
            options: Document::new(),
            typed_options: Extensions::new(),
        }
    }

    pub fn slug(mut self, slug: impl Into<String>) -> Self {
        self.slug = Some(slug.into());
        self
    }

    pub fn order(mut self, order: i64) -> Self {
        self.order = order;
        self
    }

    pub fn options(mut self, options: Document) -> Self {
        self.options = options;
        self
    }

    pub fn typed_options<T: Clone + Send + Sync + 'static>(mut self, options: T) -> Self {
        self.typed_options.insert(options);
        self
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(pub String);

impl Deref for Secret {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for Secret {
    fn from(secret: &str) -> Self {
        Self(secret.into())
    }
}

impl From<String> for Secret {
    fn from(secret: String) -> Self {
        Self(secret)
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Settings on Config.settings {
        admin: AdminConfig,
        auth: AuthSettings,
        #[serde(skip_serializing_if = "BaseAccess::is_empty")]
        base_access: BaseAccess,
        #[serde(skip_serializing_if = "String::is_empty")]
        base_path: String,
        #[serde(skip_serializing_if = "Document::is_empty")]
        body_parser: Document,
        #[serde(skip)]
        commands: IndexMap<String, Option<Command>>,
        cookie_prefix: String = "payload".into(),
        cors: Cors,
        csrf: Vec<String>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        custom: Document,
        debug: bool,
        default_depth: i64 = 1,
        default_max_text_length: i64 = 40_000,
        editor: Option<Editor>,
        email: Option<Email>,
        endpoints: Vec<Endpoint>,
        #[serde(rename = "graphQL")]
        graphql: GraphqlConfig,
        hooks: ConfigHooks,
        i18n: I18nOptions,
        index_sortable_fields: bool,
        jobs: Jobs,
        kv: Option<Kv>,
        llm_instructions: Toggle<LlmInstructions>,
        localization: Option<Localization>,
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        logging_levels: IndexMap<String, LogLevel>,
        max_depth: i64 = 10,
        on_init: async fn(Cms) -> (),
        #[serde(skip)]
        previous_secrets: Vec<Secret>,
        query_presets: Option<QueryPresets>,
        routes: Routes,
        #[serde(skip)]
        secret: Secret,
        #[serde(rename = "serverURL")]
        server_url: String,
        storage: Vec<Storage>,
        trailing_slash: bool,
        typescript: TypescriptConfig,
        upload: UploadConfig,
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct BaseAccess {
        #[serde(skip_serializing_if = "CollectionAccess::is_empty")]
        collections: CollectionAccess,
        #[serde(skip_serializing_if = "GlobalAccess::is_empty")]
        globals: GlobalAccess,
    }
}

impl BaseAccess {
    pub fn is_empty(&self) -> bool {
        self.collections.is_empty() && self.globals.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AuthSettings {
    pub jwt_order: Vec<JwtSource>,
    pub password_hash_iterations: u32,
}

impl Default for AuthSettings {
    fn default() -> Self {
        Self {
            jwt_order: vec![JwtSource::Jwt, JwtSource::Bearer, JwtSource::Cookie],
            password_hash_iterations: 600_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JwtSource {
    #[serde(rename = "JWT")]
    Jwt,
    Bearer,
    #[serde(rename = "cookie")]
    Cookie,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cors {
    pub origins: Origins,
    pub headers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origins {
    All,
    List(Vec<String>),
}

impl Default for Cors {
    fn default() -> Self {
        Self {
            origins: Origins::List(Vec::new()),
            headers: Vec::new(),
        }
    }
}

impl From<&str> for Cors {
    fn from(origin: &str) -> Self {
        Self {
            origins: match origin {
                "*" => Origins::All,
                origin => Origins::List(vec![origin.into()]),
            },
            headers: Vec::new(),
        }
    }
}

impl<const N: usize> From<[&str; N]> for Cors {
    fn from(origins: [&str; N]) -> Self {
        Self {
            origins: Origins::List(origins.map(Into::into).into()),
            headers: Vec::new(),
        }
    }
}

impl Serialize for Origins {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::All => serializer.serialize_str("*"),
            Self::List(origins) => origins.serialize(serializer),
        }
    }
}

impl Serialize for Cors {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.headers.is_empty() {
            return self.origins.serialize(serializer);
        }
        crate::json!({ "origins": self.origins, "headers": self.headers }).serialize(serializer)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Routes {
    pub admin: String,
    pub api: String,
    #[serde(rename = "graphQL")]
    pub graphql: String,
    #[serde(rename = "graphQLPlayground")]
    pub graphql_playground: String,
}

impl Default for Routes {
    fn default() -> Self {
        Self {
            admin: "/admin".into(),
            api: "/api".into(),
            graphql: "/graphql".into(),
            graphql_playground: "/graphql-playground".into(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConfigHooks {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub after_error: Vec<Hook<AfterErrorArgs, Option<AfterErrorResult>>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub after_init: Vec<Hook<Cms, ()>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LogLevel {
    #[serde(serialize_with = "disabled")]
    Off,
    Trace,
    Debug,
    Info,
    Warn,
    Error,
    Fatal,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmInstructions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<Function<AccessArgs, Access>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor: Option<Editor>,
}

toggles!(LlmInstructions);

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Localization(locales: Vec<LocaleConfig>, default_locale: String) {
        fallback: bool = true,
        filter_available_locales: async fn(FilterLocalesArgs) -> Vec<LocaleConfig>,
    }
}

impl Localization {
    pub fn locale(&self, code: &str) -> Option<&LocaleConfig> {
        self.locales.iter().find(|locale| locale.code == code)
    }
}

#[derive(Clone, Debug)]
pub struct FilterLocalesArgs {
    pub locales: Vec<LocaleConfig>,
    pub req: Req,
}

model! {
    #[derive(Clone, Debug, Serialize)]
    pub struct LocaleConfig(code: String, label: Label) {
        fallback_locale: Vec<String>,
        rtl: bool,
    }
}

impl From<&str> for LocaleConfig {
    fn from(code: &str) -> Self {
        Self::new(code, code)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct I18nOptions {
    pub fallback_language: String,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub supported_languages: IndexMap<String, Arc<Language>>,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub translations: IndexMap<String, Document>,
}

impl Default for I18nOptions {
    fn default() -> Self {
        Self {
            fallback_language: "en".into(),
            supported_languages: IndexMap::new(),
            translations: IndexMap::new(),
        }
    }
}

impl I18nOptions {
    pub fn language(&self, language: &str) -> I18n {
        let (language, strings) = match self.supported_languages.get_key_value(language) {
            Some((language, strings)) => (language.as_str(), strings.clone()),
            None => (
                self.fallback_language.as_str(),
                self.supported_languages
                    .get(&self.fallback_language)
                    .cloned()
                    .unwrap_or_default(),
            ),
        };
        I18n {
            language: language.into(),
            fallback_language: self.fallback_language.as_str().into(),
            strings,
        }
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct GraphqlConfig {
        disable: bool,
        disable_introspection_in_production: bool = true,
        disable_playground_in_production: bool = true,
        max_complexity: i64 = 1000,
        #[serde(deserialize_with = "crate::data::if_list")]
        mutations: Vec<GraphqlOperation>,
        #[serde(deserialize_with = "crate::data::if_list")]
        queries: Vec<GraphqlOperation>,
        schema_output_file: String = "schema.graphql".into(),
        type_definitions: Option<String>,
        validation_rules: fn(GraphqlRuleArgs) -> Vec<GraphqlRuleError>,
    }
}

#[derive(Clone, Debug)]
pub struct GraphqlRuleArgs {
    pub query: Arc<str>,
    pub operation_name: Option<String>,
    pub variables: Arc<Document>,
    pub fields: Vec<GraphqlQueryField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphqlQueryField {
    pub name: String,
    pub depth: usize,
    pub position: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphqlRuleError {
    pub message: String,
    pub position: Option<usize>,
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct GraphqlOperation(name: String, output: String) {
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        args: IndexMap<String, String>,
        description: Option<String>,
        resolve: async fn(GraphqlOperationArgs) -> Value,
    }
}

#[derive(Clone, Debug)]
pub struct GraphqlOperationArgs {
    pub args: Document,
    pub req: Req,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QueryPresets {
    pub access: QueryPresetAccess,
    pub constraints: QueryPresetConstraints,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter_constraints: Option<Function<FilterConstraintsArgs, Vec<SelectOption>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<Labels>,
}

#[derive(Clone, Debug)]
pub struct FilterConstraintsArgs {
    pub data: Arc<Document>,
    pub options: Vec<SelectOption>,
    pub req: Req,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct QueryPresetAccess {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub create: Option<Function<AccessArgs, Access>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete: Option<Function<AccessArgs, Access>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<Function<AccessArgs, Access>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update: Option<Function<AccessArgs, Access>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct QueryPresetConstraints {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub create: Vec<QueryPresetConstraint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub delete: Vec<QueryPresetConstraint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub read: Vec<QueryPresetConstraint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub update: Vec<QueryPresetConstraint>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QueryPresetConstraint {
    pub access: Function<AccessArgs, Access>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
    pub label: String,
    pub value: String,
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct TypescriptConfig {
        auto_generate: bool = true,
        declare: Toggle<TypescriptDeclare>,
        generate_input_types: bool,
        output_file: String = "payload-types.ts".into(),
        post_process: Vec<SyncFunction<PostProcessArgs, String>>,
        schema: Vec<SyncFunction<TypesSchemaArgs, Value>>,
        strict_draft_types: bool,
    }
}

#[derive(Clone, Debug)]
pub struct PostProcessArgs {
    pub compiled_types: String,
    pub config: Arc<SanitizedConfig>,
}

#[derive(Clone, Debug)]
pub struct TypesSchemaArgs {
    pub config: Arc<SanitizedConfig>,
    pub i18n: I18n,
    pub json_schema: Value,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TypescriptDeclare {
    #[serde(rename = "ignoreTSError")]
    pub ignore_ts_error: bool,
}

toggles!(TypescriptDeclare);

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct UploadConfig {
        abort_on_limit: Option<bool>,
        adapters: Vec<String>,
        create_parent_path: bool,
        debug: bool,
        #[serde(skip_serializing_if = "Document::is_empty")]
        limits: Document,
        parse_nested: bool,
        preserve_extension: Option<Value>,
        request_size_limit: Option<i64>,
        response_on_limit: Option<String>,
        safe_file_names: Option<Value>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        sessions: Document,
        temp_file_dir: Option<String>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        transfer: Document,
        transformers: Vec<UploadTransformer>,
        upload_timeout: Option<i64>,
        uri_decode_file_names: bool,
        use_temp_files: bool,
    }
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct AdminConfig {
        auto_login: Toggle<AutoLogin>,
        auto_refresh: bool,
        avatar: Avatar,
        #[serde(skip)]
        component_data: IndexMap<String, Function<ComponentDataArgs, ComponentData>>,
        #[serde(skip_serializing_if = "Document::is_empty")]
        components: Document,
        constrain_width: bool,
        #[serde(skip_serializing_if = "Document::is_empty")]
        custom: Document,
        dashboard: Dashboard,
        date_format: String = "MMMM do yyyy, h:mm a".into(),
        #[serde(skip_serializing_if = "Document::is_empty")]
        dependencies: Document,
        disable: bool,
        live_preview: Option<LivePreview>,
        meta: AdminMeta,
        routes: AdminRoutes,
        suppress_hydration_warning: bool,
        theme: Theme,
        timezones: AdminTimezones,
        #[serde(skip_serializing_if = "Document::is_empty")]
        toast: Document,
        user: Option<String>,
    }
}

impl AdminConfig {
    pub fn component(mut self, path: &str, component: impl Into<Component>) -> Self {
        set_component(&mut self.components, path, &component.into(), false);
        self
    }

    pub fn add_component(mut self, path: &str, component: impl Into<Component>) -> Self {
        set_component(&mut self.components, path, &component.into(), true);
        self
    }

    pub fn load_component_data<M>(
        mut self,
        component: impl Into<String>,
        data: impl IntoFunction<ComponentDataArgs, ComponentData, M>,
    ) -> Self {
        self.component_data
            .insert(component.into(), data.into_function());
        self
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoLogin {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub prefill_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
}

toggles!(AutoLogin);

impl fmt::Debug for AutoLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AutoLogin")
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Avatar {
    Default,
    #[default]
    Gravatar,
    #[serde(untagged)]
    Custom {
        #[serde(rename = "Component")]
        component: Component,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    #[default]
    All,
    Dark,
    Light,
}

model! {
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct AdminMeta {
        #[serde(rename = "defaultOGImageType")]
        default_og_image_type: String = "dynamic".into(),
        robots: Value = "noindex, nofollow".into(),
        title_suffix: String = "- Payload".into(),
        #[serde(flatten)]
        other: Document,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AdminRoutes {
    pub account: String,
    pub create_first_user: String,
    pub forgot: String,
    pub inactivity: String,
    pub login: String,
    pub logout: String,
    pub reset: String,
    pub unauthorized: String,
}

impl Default for AdminRoutes {
    fn default() -> Self {
        Self {
            account: "/account".into(),
            create_first_user: "/create-first-user".into(),
            forgot: "/forgot".into(),
            inactivity: "/logout-inactivity".into(),
            login: "/login".into(),
            logout: "/logout".into(),
            reset: "/reset".into(),
            unauthorized: "/unauthorized".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AdminTimezones {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_timezone: Option<String>,
    #[serde(
        deserialize_with = "crate::data::if_list",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub supported_timezones: Vec<TimezoneOption>,
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Dashboard {
        default_layout: Option<DashboardLayout>,
        widgets: Vec<Widget>,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DashboardLayout {
    Fixed(Vec<WidgetInstance>),
    Function(Function<Req, Vec<WidgetInstance>>),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WidgetInstance {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Document>,
    pub widget_slug: String,
    pub width: WidgetWidth,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WidgetWidth {
    XSmall,
    Small,
    #[default]
    Medium,
    Large,
    XLarge,
    Full,
}

model! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Widget(slug: String, #[serde(rename = "Component")] component: Component) {
        fields: Vec<Field>,
        label: Option<Label>,
        max_width: Option<WidgetWidth>,
        min_width: Option<WidgetWidth>,
    }
}

fn disabled<S: Serializer>(serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_bool(false)
}

outputs! {
    Config => Config: |config| config;
    Vec<LocaleConfig> => Vec<LocaleConfig>: |locales| locales;
    Vec<WidgetInstance> => Vec<WidgetInstance>: |layout| layout;
}
