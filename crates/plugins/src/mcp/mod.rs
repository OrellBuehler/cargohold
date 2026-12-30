mod access;
mod endpoint;
mod items;
mod login_token;
mod messages;
mod oauth;
mod oauth_server;
mod seal;
mod server;
mod stdio;
mod tools;
mod uri_template;
mod view;

use std::sync::Arc;

use cargohold_contracts::{
    Config, Document, Endpoint, IntoOutput, Permissions, Plugin, Req, Result, User, Value,
    document, json,
};
use indexmap::IndexMap;
use serde::Serialize;

use crate::options::options;

pub const MCP_PLUGIN: &str = "@payloadcms/plugin-mcp";

options! {
    pub struct McpOptions {
        access: async fn(McpAccessArgs) -> bool,
        after_tool_call: [async fn(AfterToolCallArgs) -> ToolResponse],
        collections: IndexMap<String, McpEntity>,
        disabled: bool,
        globals: IndexMap<String, McpEntity>,
        instructions: Option<String>,
        max_request_body_size: Option<usize>,
        oauth: McpOauth,
        override_get_authorized_mcp: async fn(AuthorizeMcpArgs) -> AuthorizedMcp,
        prompts: IndexMap<String, McpPrompt>,
        resources: IndexMap<String, McpResource>,
        server_info: Document,
        tools: IndexMap<String, McpTool>,
        verbose_logs: bool,
    }
}

impl McpOptions {
    pub fn collection(mut self, slug: impl Into<String>, collection: McpEntity) -> Self {
        self.collections.insert(slug.into(), collection);
        self
    }

    pub fn global(mut self, slug: impl Into<String>, global: McpEntity) -> Self {
        self.globals.insert(slug.into(), global);
        self
    }

    pub fn prompt(mut self, name: impl Into<String>, prompt: McpPrompt) -> Self {
        self.prompts.insert(name.into(), prompt);
        self
    }

    pub fn resource(mut self, name: impl Into<String>, resource: McpResource) -> Self {
        self.resources.insert(name.into(), resource);
        self
    }

    pub fn tool(mut self, name: impl Into<String>, tool: McpTool) -> Self {
        self.tools.insert(name.into(), tool);
        self
    }
}

options! {
    pub struct McpEntity {
        description: Option<String>,
        override_response: fn(OverrideResponseArgs) -> ToolResponse,
        tools: IndexMap<String, Option<McpTool>>,
    }
}

impl McpEntity {
    pub fn tool(mut self, name: impl Into<String>, tool: McpTool) -> Self {
        self.tools.insert(name.into(), Some(tool));
        self
    }

    pub fn without_tool(mut self, name: impl Into<String>) -> Self {
        self.tools.insert(name.into(), None);
        self
    }
}

options! {
    pub struct McpTool {
        access: async fn(McpAccessArgs) -> bool,
        annotations: Document,
        description: Option<String>,
        handler: async fn(ToolArgs) -> ToolResponse,
        input: Option<Arc<Value>>,
        output: Option<Arc<Value>>,
        override_response: fn(OverrideResponseArgs) -> ToolResponse,
    }
}

options! {
    pub struct McpPrompt {
        access: async fn(McpAccessArgs) -> bool,
        args_schema: Option<Arc<Value>>,
        description: String,
        handler: async fn(PromptArgs) -> PromptResponse,
        title: String,
    }
}

options! {
    pub struct McpResource {
        access: async fn(McpAccessArgs) -> bool,
        description: String,
        handler: async fn(ResourceArgs) -> ResourceResponse,
        mime_type: String,
        title: String,
        uri: String,
    }
}

#[derive(Clone, Debug)]
pub enum McpOauth {
    Off,
    Builtin(BuiltinOauth),
    External(ExternalOauth),
}

impl Default for McpOauth {
    fn default() -> Self {
        Self::Builtin(BuiltinOauth::default())
    }
}

impl From<bool> for McpOauth {
    fn from(is_on: bool) -> Self {
        if is_on { Self::default() } else { Self::Off }
    }
}

impl From<BuiltinOauth> for McpOauth {
    fn from(oauth: BuiltinOauth) -> Self {
        Self::Builtin(oauth)
    }
}

impl From<ExternalOauth> for McpOauth {
    fn from(oauth: ExternalOauth) -> Self {
        Self::External(oauth)
    }
}

options! {
    pub struct BuiltinOauth {
        authenticate: async fn(OauthTokenArgs) -> Option<User>,
        exchange_token: async fn(ExchangeTokenArgs) -> Option<OauthTokens>,
        issue_token: async fn(IssueTokenArgs) -> OauthTokens,
        refresh_token: async fn(RefreshTokenArgs) -> Option<OauthTokens>,
        resource: fn(Req) -> String,
    }
}

options! {
    pub struct ExternalOauth {
        authenticate: async fn(OauthTokenArgs) -> Option<User>,
        authorization_servers: async fn(Req) -> Vec<String>,
        resource: fn(Req) -> String,
        scopes: Vec<String>,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OauthTokens {
    pub access_token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_in: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
}

#[derive(Clone, Debug)]
pub struct OauthTokenArgs {
    pub req: Req,
    pub token: String,
}

#[derive(Clone, Debug)]
pub struct IssueTokenArgs {
    pub client_name: String,
    pub redirect_uri: String,
    pub req: Req,
}

#[derive(Clone, Debug)]
pub struct RefreshTokenArgs {
    pub refresh_token: String,
    pub req: Req,
    pub reuse_interval: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct ExchangeTokenArgs {
    pub client_name: String,
    pub req: Req,
    pub subject_token: String,
    pub subject_token_type: String,
}

#[derive(Clone, Debug)]
pub struct McpAccessArgs {
    pub permissions: Option<Arc<Permissions>>,
    pub req: Req,
    pub slug: String,
}

#[derive(Clone, Debug)]
pub struct AuthorizeMcpArgs {
    pub is_http: bool,
    pub items: Vec<Arc<McpItem>>,
    pub override_access: bool,
    pub req: Req,
}

#[derive(Clone, Debug, Default)]
pub struct AuthorizedMcp {
    pub items: Vec<Arc<McpItem>>,
    pub override_access: bool,
    pub user: Option<User>,
}

#[derive(Clone, Debug)]
pub struct McpItem {
    pub config_key: String,
    pub is_builtin: bool,
    pub label: String,
    pub mcp_name: String,
    pub kind: McpItemKind,
}

impl McpItem {
    pub fn collection_slug(&self) -> Option<&str> {
        match &self.kind {
            McpItemKind::CollectionTool { slug, .. } => Some(slug),
            _ => None,
        }
    }

    pub fn global_slug(&self) -> Option<&str> {
        match &self.kind {
            McpItemKind::GlobalTool { slug, .. } => Some(slug),
            _ => None,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self.kind {
            McpItemKind::CollectionTool { .. } => "collectionTool",
            McpItemKind::GlobalTool { .. } => "globalTool",
            McpItemKind::Tool(_) => "tool",
            McpItemKind::Prompt(_) => "prompt",
            McpItemKind::Resource(_) => "resource",
        }
    }
}

#[derive(Clone, Debug)]
pub enum McpItemKind {
    CollectionTool { slug: String, tool: McpTool },
    GlobalTool { slug: String, tool: McpTool },
    Tool(McpTool),
    Prompt(McpPrompt),
    Resource(McpResource),
}

#[derive(Clone, Debug)]
pub struct ToolArgs {
    pub input: Document,
    pub mcp: Arc<AuthorizedMcp>,
    pub req: Req,
    pub slug: String,
}

#[derive(Clone, Debug)]
pub struct OverrideResponseArgs {
    pub doc: Document,
    pub req: Req,
    pub response: ToolResponse,
}

#[derive(Clone, Debug)]
pub struct AfterToolCallArgs {
    pub input: Document,
    pub req: Req,
    pub response: ToolResponse,
    pub tool_name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolResponse {
    pub content: Vec<Value>,
    #[serde(skip)]
    pub doc: Option<Document>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_error: Option<bool>,
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<Document>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structured_content: Option<Value>,
}

impl ToolResponse {
    pub fn text(text: impl Into<String>) -> Self {
        Self::default().and_text(text)
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self::text(text).is_error(true)
    }

    pub fn and_text(mut self, text: impl Into<String>) -> Self {
        let text: String = text.into();
        self.content.push(json!({ "type": "text", "text": text }));
        self
    }

    pub fn doc(mut self, doc: Document) -> Self {
        self.doc = Some(doc);
        self
    }

    pub fn is_error(mut self, is_error: bool) -> Self {
        self.is_error = Some(is_error);
        self
    }

    pub fn structured_content(mut self, content: impl Into<Value>) -> Self {
        self.structured_content = Some(content.into());
        self
    }
}

#[derive(Clone, Debug)]
pub struct PromptArgs {
    pub input: Document,
    pub req: Req,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PromptResponse {
    pub messages: Vec<Value>,
}

impl PromptResponse {
    pub fn new() -> Self {
        Self::default()
    }

    fn message(mut self, role: &str, text: String) -> Self {
        let content = json!({ "type": "text", "text": text });
        self.messages
            .push(json!({ "role": role, "content": content }));
        self
    }

    pub fn user(self, text: impl Into<String>) -> Self {
        self.message("user", text.into())
    }

    pub fn assistant(self, text: impl Into<String>) -> Self {
        self.message("assistant", text.into())
    }
}

#[derive(Clone, Debug)]
pub struct ResourceArgs {
    pub params: Document,
    pub req: Req,
    pub uri: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ResourceResponse {
    pub contents: Vec<Value>,
}

impl ResourceResponse {
    pub fn text(uri: impl Into<String>, text: impl Into<String>) -> Self {
        Self::default().and_text(uri, text)
    }

    pub fn and_text(mut self, uri: impl Into<String>, text: impl Into<String>) -> Self {
        let (uri, text): (String, String) = (uri.into(), text.into());
        self.contents.push(json!({ "uri": uri, "text": text }));
        self
    }
}

macro_rules! outputs {
    ($($name:ty),+) => {
        $(impl IntoOutput<$name> for $name {
            fn into_output(self) -> Result<$name> {
                Ok(self)
            }
        })+
    };
}

outputs!(
    AuthorizedMcp,
    OauthTokens,
    PromptResponse,
    ResourceResponse,
    ToolResponse
);

impl IntoOutput<Option<Self>> for OauthTokens {
    fn into_output(self) -> Result<Option<Self>> {
        Ok(Some(self))
    }
}

#[derive(Debug)]
struct Setup {
    items: Vec<Arc<McpItem>>,
    options: McpOptions,
}

impl Setup {
    fn has_oauth(&self) -> bool {
        !matches!(self.options.oauth, McpOauth::Off)
    }
}

pub fn mcp_plugin(options: McpOptions) -> Plugin {
    Plugin::new(|config: Config| {
        let options = config.plugin_options::<McpOptions>();
        let options = options.cloned().unwrap_or_default();
        if options.disabled {
            return Ok(config);
        }
        extend(config, options)
    })
    .slug(MCP_PLUGIN)
    .order(10)
    .typed_options(options)
}

fn extend(mut config: Config, options: McpOptions) -> Result<Config> {
    let items = items::items(&config, &options)?;
    let setup = Arc::new(Setup { items, options });

    let views = config.settings.admin.components.entry("views");
    let views = views.or_insert_with(|| Document::new().into());
    if let Value::Object(views) = views {
        let view = document! {
            "Component": view::COMPONENT,
            "exact": true,
            "meta": { "title": "Allow an MCP client" },
            "path": oauth_server::AUTHORIZE_VIEW,
        };
        views.insert("mcpAuthorize".into(), view.into());
    }
    let admin = std::mem::take(&mut config.settings.admin);
    config.settings.admin =
        admin.load_component_data(view::COMPONENT, view::authorize_view(setup.clone()));

    let serve = endpoint::endpoint(setup.clone());
    let metadata = oauth::metadata_endpoint(setup.clone());
    config = config
        .endpoint(Endpoint::post("/mcp", serve.clone()).without_auth())
        .endpoint(Endpoint::get("/mcp", serve).without_auth())
        .endpoint(Endpoint::get("/mcp/oauth-protected-resource", metadata).without_auth());
    config
        .settings
        .endpoints
        .extend(oauth_server::endpoints(&setup));
    Ok(config.command(stdio::COMMAND, stdio::command(setup)))
}
