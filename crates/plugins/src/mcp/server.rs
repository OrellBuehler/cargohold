use std::sync::Arc;

use cargohold_app::check_args;
use cargohold_contracts::{Document, Error, Req, Value, document, json};
use cargohold_js::stringify;
use indexmap::IndexMap;
use url::Url;

use super::{
    AfterToolCallArgs, AuthorizedMcp, McpItem, McpItemKind, McpPrompt, McpResource, McpTool,
    OverrideResponseArgs, PromptArgs, ResourceArgs, Setup, ToolArgs, ToolResponse,
    messages::{LEGACY_VERSIONS, MODERN_VERSION},
    uri_template::{UriTemplate, is_template},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Era {
    Legacy,
    Modern,
}

#[derive(Debug)]
pub(super) struct RpcError {
    pub code: i64,
    pub data: Option<Value>,
    pub message: String,
}

pub(super) const INVALID_PARAMS: i64 = -32602;
pub(super) const METHOD_NOT_FOUND: i64 = -32601;
const INTERNAL: i64 = -32603;

impl RpcError {
    fn invalid(message: String) -> Self {
        Self {
            code: INVALID_PARAMS,
            data: None,
            message,
        }
    }
}

impl From<Error> for RpcError {
    fn from(error: Error) -> Self {
        Self {
            code: INTERNAL,
            data: None,
            message: error.message.clone(),
        }
    }
}

type Answer<T = Value> = std::result::Result<T, RpcError>;

pub(super) struct Server {
    era: Era,
    mcp: Arc<AuthorizedMcp>,
    prompts: IndexMap<String, Arc<McpItem>>,
    req: Req,
    resources: IndexMap<String, Arc<McpItem>>,
    setup: Arc<Setup>,
    tools: IndexMap<String, Arc<McpItem>>,
}

fn tool_of(item: &McpItem) -> Option<&McpTool> {
    match &item.kind {
        McpItemKind::CollectionTool { tool, .. }
        | McpItemKind::GlobalTool { tool, .. }
        | McpItemKind::Tool(tool) => Some(tool),
        _ => None,
    }
}

fn with_type(schema: &Value) -> Value {
    let mut typed = document! { "type": "object" };
    typed.extend(schema.as_object().cloned().unwrap_or_default());
    typed.into()
}

fn is_object_schema(schema: &Value) -> bool {
    match schema.get("type") {
        Some(kind) => kind == "object",
        None => ["properties", "additionalProperties", "required"]
            .iter()
            .any(|name| schema.get(name).is_some()),
    }
}

fn issues_text(issues: &[(String, String)]) -> String {
    let issues = issues.iter().map(|(path, message)| match path.as_str() {
        "" => message.clone(),
        path => format!("{path}: {message}"),
    });
    issues.collect::<Vec<_>>().join(", ")
}

fn text_param<'a>(params: &'a Value, name: &str, method: &str) -> Answer<&'a str> {
    params[name].as_str().ok_or_else(|| {
        RpcError::invalid(format!(
            "Invalid params for {method}: {name}: Invalid input: expected string"
        ))
    })
}

impl Server {
    pub fn new(setup: Arc<Setup>, mcp: AuthorizedMcp, req: Req, era: Era) -> Result<Self, Error> {
        let mut server = Self {
            era,
            mcp: Arc::new(mcp),
            prompts: IndexMap::new(),
            req,
            resources: IndexMap::new(),
            setup,
            tools: IndexMap::new(),
        };
        for item in &server.mcp.items {
            let name = item.mcp_name.clone();
            let (list, kind) = match &item.kind {
                McpItemKind::Prompt(_) => (&mut server.prompts, "Prompt"),
                McpItemKind::Resource(_) => (&mut server.resources, "Resource"),
                _ => (&mut server.tools, "Tool"),
            };
            if let Some(known) = list.get(&name) {
                let is_shared = matches!(
                    (&known.kind, &item.kind),
                    (
                        McpItemKind::CollectionTool { .. },
                        McpItemKind::CollectionTool { .. }
                    ) | (
                        McpItemKind::GlobalTool { .. },
                        McpItemKind::GlobalTool { .. }
                    )
                );
                if !is_shared {
                    return Err(Error::internal(format!(
                        "Error initializing MCP handler: Error: {kind} {name} is already registered"
                    )));
                }
                continue;
            }
            list.insert(name, item.clone());
        }
        Ok(server)
    }

    pub fn info(&self) -> Value {
        let mut info = document! { "name": "Payload MCP Server", "version": "1.0.0" };
        info.extend(self.setup.options.server_info.clone());
        info.into()
    }

    fn capabilities(&self) -> Value {
        let mut capabilities = Document::new();
        for (name, items) in [
            ("tools", &self.tools),
            ("prompts", &self.prompts),
            ("resources", &self.resources),
        ] {
            if !items.is_empty() {
                capabilities.insert(name.into(), json!({ "listChanged": true }));
            }
        }
        capabilities.into()
    }

    pub async fn answer(&self, method: &str, params: &Value) -> Answer {
        let is_legacy = self.era == Era::Legacy;
        let mut result = match method {
            "initialize" if is_legacy => self.initialize(params),
            "ping" if is_legacy => json!({}),
            "server/discover" if !is_legacy => {
                let mut result = json!({
                    "supportedVersions": [MODERN_VERSION],
                    "capabilities": self.capabilities(),
                });
                self.add_instructions(&mut result);
                result
            }
            "tools/list" if !self.tools.is_empty() => self.list_tools(),
            "tools/call" if !self.tools.is_empty() => self.call_tool(params).await?,
            "prompts/list" if !self.prompts.is_empty() => self.list_prompts(),
            "prompts/get" if !self.prompts.is_empty() => self.get_prompt(params).await?,
            "resources/list" if !self.resources.is_empty() => self.list_resources(false),
            "resources/templates/list" if !self.resources.is_empty() => self.list_resources(true),
            "resources/read" if !self.resources.is_empty() => self.read_resource(params).await?,
            _ => {
                return Err(RpcError {
                    code: METHOD_NOT_FOUND,
                    data: None,
                    message: "Method not found".into(),
                });
            }
        };
        if !is_legacy {
            self.finish(method, &mut result);
        }
        Ok(result)
    }

    fn finish(&self, method: &str, result: &mut Value) {
        result["resultType"] = "complete".into();
        if !["tools/call", "prompts/get"].contains(&method) {
            result["ttlMs"] = 0.into();
            result["cacheScope"] = "private".into();
        }
        result["_meta"]["io.modelcontextprotocol/serverInfo"] = self.info();
    }

    fn add_instructions(&self, result: &mut Value) {
        if let Some(instructions) = &self.setup.options.instructions {
            result["instructions"] = instructions.as_str().into();
        }
    }

    fn initialize(&self, params: &Value) -> Value {
        let requested = params["protocolVersion"].as_str().unwrap_or_default();
        let known = LEGACY_VERSIONS.iter().find(|known| **known == requested);
        let mut result = json!({
            "protocolVersion": known.unwrap_or(&LEGACY_VERSIONS[0]),
            "capabilities": self.capabilities(),
            "serverInfo": self.info(),
        });
        self.add_instructions(&mut result);
        result
    }

    fn list_tools(&self) -> Value {
        let tools = self.tools.iter().filter_map(|(name, item)| {
            let tool = tool_of(item)?;
            let empty = || json!({ "type": "object", "properties": {} });
            let mut listed = json!({
                "name": name,
                "description": tool.description,
                "inputSchema": tool.input.as_deref().map_or_else(empty, with_type),
            });
            if !tool.annotations.is_empty() {
                listed["annotations"] = tool.annotations.clone().into();
            }
            if let Some(output) = tool.output.as_deref() {
                listed["outputSchema"] = match (is_object_schema(output), self.era) {
                    (true, _) => with_type(output),
                    (false, Era::Modern) => output.clone(),
                    (false, Era::Legacy) => json!({
                        "type": "object",
                        "properties": { "result": output },
                        "required": ["result"],
                    }),
                };
            }
            Some(listed)
        });
        json!({ "tools": tools.collect::<Vec<_>>() })
    }

    async fn call_tool(&self, params: &Value) -> Answer {
        let name = text_param(params, "name", "tools/call")?;
        let item = self.tools.get(name);
        let Some((item, tool)) = item.and_then(|item| Some((item, tool_of(item)?))) else {
            return Err(RpcError::invalid(format!("Tool {name} not found")));
        };
        let response = match self.run_tool(item, tool, &params["arguments"]).await {
            Ok(response) => response,
            Err(error) => ToolResponse::error(error.message.as_str()),
        };
        Ok(self.wire_response(response, tool)?)
    }

    fn wire_response(&self, mut response: ToolResponse, tool: &McpTool) -> Result<Value, Error> {
        if let Some(structured) = &response.structured_content {
            let is_wrapped = self.era == Era::Legacy
                && (tool.output.as_deref()).is_some_and(|output| !is_object_schema(output));
            if response.content.is_empty() {
                response = response.clone().and_text(stringify(structured));
            }
            if is_wrapped && let Some(structured) = &mut response.structured_content {
                *structured = json!({ "result": structured.take() });
            }
        }
        Ok(serde_json::to_value(response)?)
    }

    async fn run_tool(
        &self,
        item: &McpItem,
        tool: &McpTool,
        input: &Value,
    ) -> Result<ToolResponse, Error> {
        let name = item.mcp_name.as_str();
        let empty = json!({});
        let input = if input.is_null() { &empty } else { input };
        let input = match &tool.input {
            Some(schema) => {
                let builtin = item.is_builtin.then_some(name);
                match check_args(builtin, schema, input)? {
                    Ok(input) => input,
                    Err(issues) => {
                        return Ok(ToolResponse::error(format!(
                            "Input validation error: Invalid arguments for tool {name}: {}",
                            issues_text(&issues)
                        )));
                    }
                }
            }
            None => empty,
        };
        let input = match input {
            Value::Object(input) => input,
            _ => Document::new(),
        };
        let response = self.call_handler(item, input).await?;
        let Some(output) = tool.output.as_deref() else {
            return Ok(response);
        };
        if response.is_error == Some(true) {
            return Ok(response);
        }
        let Some(structured) = &response.structured_content else {
            return Ok(ToolResponse::error(format!(
                "Output validation error: Tool {name} has an output schema but no structured content was provided"
            )));
        };
        Ok(match check_args(None, output, structured)? {
            Ok(_) => response,
            Err(issues) => ToolResponse::error(format!(
                "Output validation error: Invalid structured content for tool {name}: {}",
                issues_text(&issues)
            )),
        })
    }

    async fn call_handler(&self, item: &McpItem, input: Document) -> Result<ToolResponse, Error> {
        let name = &item.mcp_name;
        let slug = input.get("slug").and_then(Value::as_str);
        let slug = slug.unwrap_or_default().to_owned();
        let entity = match &item.kind {
            McpItemKind::CollectionTool { .. } => "collection",
            McpItemKind::GlobalTool { .. } => "global",
            _ => "",
        };
        let own;
        let item = if entity.is_empty() {
            item
        } else if slug.is_empty() {
            return Ok(ToolResponse::error(format!(
                "Error: \"{name}\" requires slug. Use getConfigInfo to inspect {entity} slugs."
            )));
        } else {
            let found = self.mcp.items.iter().find(|candidate| {
                let candidate_slug = match (&candidate.kind, entity) {
                    (McpItemKind::CollectionTool { slug, .. }, "collection")
                    | (McpItemKind::GlobalTool { slug, .. }, "global") => slug,
                    _ => return false,
                };
                candidate.mcp_name == *name && *candidate_slug == slug
            });
            let Some(found) = found else {
                return Ok(ToolResponse::error(format!(
                    "Error: MCP access to \"{name}\" is not enabled for {entity} \"{slug}\""
                )));
            };
            own = found.clone();
            &own
        };
        let Some(tool) = tool_of(item) else {
            return Err(Error::internal(format!("Tool {name} not found")));
        };
        let handler = tool.handler.as_ref();
        let handler =
            handler.ok_or_else(|| Error::internal(format!("Tool {name} has no handler")))?;
        if self.setup.options.verbose_logs {
            tracing::info!("[plugin-mcp] Calling {name} {slug}");
        }
        let response = handler.call(ToolArgs {
            input: input.clone(),
            mcp: self.mcp.clone(),
            req: self.req.clone(),
            slug,
        });
        let mut response = response.await?;
        if let Some(change) = &tool.override_response {
            response = change.call(OverrideResponseArgs {
                doc: response.doc.clone().unwrap_or_default(),
                req: self.req.clone(),
                response,
            });
        }
        for hook in &self.setup.options.after_tool_call {
            let args = AfterToolCallArgs {
                input: input.clone(),
                req: self.req.clone(),
                response,
                tool_name: name.clone(),
            };
            response = hook.call(args).await?;
        }
        Ok(response)
    }

    fn list_prompts(&self) -> Value {
        let prompts = self.prompts.iter().filter_map(|(name, item)| {
            let McpItemKind::Prompt(prompt) = &item.kind else {
                return None;
            };
            let mut listed = json!({
                "name": name,
                "title": prompt.title,
                "description": prompt.description,
            });
            if let Some(schema) = &prompt.args_schema {
                let required = schema["required"].as_array().cloned().unwrap_or_default();
                let properties = schema["properties"].as_object().into_iter().flatten();
                let arguments = properties.map(|(name, property)| {
                    let is_required = required.iter().any(|one| one == name);
                    let mut argument = json!({ "name": name });
                    if let Some(description) = property.get("description") {
                        argument["description"] = description.clone();
                    }
                    argument["required"] = is_required.into();
                    argument
                });
                listed["arguments"] = arguments.collect();
            }
            Some(listed)
        });
        json!({ "prompts": prompts.collect::<Vec<_>>() })
    }

    async fn get_prompt(&self, params: &Value) -> Answer {
        let name = text_param(params, "name", "prompts/get")?;
        let Some(McpItemKind::Prompt(McpPrompt {
            args_schema,
            handler: Some(handler),
            ..
        })) = self.prompts.get(name).map(|item| &item.kind)
        else {
            return Err(RpcError::invalid(format!("Prompt {name} not found")));
        };
        let mut input = params.get("arguments").cloned().unwrap_or_default();
        if input.is_null() {
            input = json!({});
        }
        if let Some(schema) = args_schema {
            input = check_args(None, schema, &input)?.map_err(|issues| {
                let issues = issues_text(&issues);
                RpcError::invalid(format!("Invalid arguments for prompt {name}: {issues}"))
            })?;
        }
        let input = match input {
            Value::Object(input) => input,
            _ => Document::new(),
        };
        let args = PromptArgs {
            input,
            req: self.req.clone(),
        };
        let response = handler.call(args).await?;
        Ok(json!({ "messages": response.messages }))
    }

    fn list_resources(&self, of_templates: bool) -> Value {
        let resources = self.resources.iter().filter_map(|(name, item)| {
            let McpItemKind::Resource(resource) = &item.kind else {
                return None;
            };
            if is_template(&resource.uri) != of_templates {
                return None;
            }
            let (uri, name) = (("uri", &resource.uri), ("name", name));
            let first = match of_templates {
                true => [name, ("uriTemplate", &resource.uri)],
                false => [uri, name],
            };
            let rest = [
                ("description", &resource.description),
                ("mimeType", &resource.mime_type),
                ("title", &resource.title),
            ];
            let listed: Document = first
                .into_iter()
                .chain(rest)
                .map(|(key, value)| (key.to_owned(), Value::from(value.as_str())))
                .collect();
            Some(Value::from(listed))
        });
        let key = if of_templates {
            "resourceTemplates"
        } else {
            "resources"
        };
        json!({ key: resources.collect::<Vec<_>>() })
    }

    async fn read_resource(&self, params: &Value) -> Answer {
        let given = text_param(params, "uri", "resources/read")?;
        let Ok(uri) = Url::parse(given) else {
            return Err(RpcError {
                code: INVALID_PARAMS,
                data: Some(json!({ "uri": given, "reason": "invalid_uri" })),
                message: format!("Resource URI {given} is invalid"),
            });
        };
        let uri = uri.as_str();
        let resources = || {
            self.resources.values().filter_map(|item| match &item.kind {
                McpItemKind::Resource(resource) => Some(resource),
                _ => None,
            })
        };
        let fixed = |resource: &&McpResource| resource.uri == uri && !is_template(uri);
        let found = resources()
            .find(fixed)
            .map(|resource| (resource, Document::new()));
        let found = found.or_else(|| {
            let mut templates = resources().filter(|resource| is_template(&resource.uri));
            templates.find_map(|resource| {
                let params = UriTemplate::new(&resource.uri).matches(uri)?;
                Some((resource, params))
            })
        });
        let handler =
            found.and_then(|(resource, params)| Some((resource.handler.as_ref()?, params)));
        let Some((handler, params)) = handler else {
            return Err(RpcError {
                code: INVALID_PARAMS,
                data: Some(json!({ "uri": given })),
                message: format!("Resource not found: {given}"),
            });
        };
        let args = ResourceArgs {
            params,
            req: self.req.clone(),
            uri: uri.into(),
        };
        let response = handler.call(args).await?;
        Ok(json!({ "contents": response.contents }))
    }
}
