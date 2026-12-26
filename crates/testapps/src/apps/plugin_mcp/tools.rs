use cargohold::{
    Config, Create, Document, DocumentExt, Id, LocalApi, Plugin, Req, Result, UpdateById, Value,
    document,
    js::{Js, Prop, log, random, stringify},
    json,
    plugins::mcp::{
        AfterToolCallArgs, McpEntity, McpOptions, McpPrompt, McpResource, McpTool,
        OverrideResponseArgs, PromptArgs, PromptResponse, ResourceArgs, ResourceResponse, ToolArgs,
        ToolResponse, mcp_plugin,
    },
};

pub fn injecting_plugin(place: &'static str) -> Plugin {
    Plugin::new(move |mut config: Config| {
        if let Some(options) = config.plugin_options_mut::<McpOptions>() {
            let tool = McpTool::new()
                .description(format!("Tool injected by a plugin listed {place} mcp"))
                .handler(move |_: ToolArgs| ToolResponse::text(format!("injected-{place}")))
                .input(json!({ "type": "object", "properties": {} }));
            let name = match place {
                "before" => "injectedBefore",
                _ => "injectedAfter",
            };
            options.tools.insert(name.into(), tool);
        }
        config
    })
    .slug(format!("{place}-mcp"))
    .order(1)
}

fn own_id(req: &Req) -> Option<Id> {
    req.user.as_ref().and_then(|user| user.id())
}

fn override_posts(args: OverrideResponseArgs) -> ToolResponse {
    log::info("[Override MCP response for Posts]:");
    args.response.and_text("Override MCP response for Posts!")
}

async fn publish(args: ToolArgs) -> Result<ToolResponse> {
    let ToolArgs {
        input,
        mcp,
        req,
        slug,
    } = args;
    let id = input.text("id").unwrap_or_default();
    let data = document! { "_status": "published" };
    let update = UpdateById::new(slug.as_str(), id, data)
        .override_access(mcp.override_access)
        .req(&req);
    let result = Value::from(req.cms.update_by_id(update).await?);
    Ok(ToolResponse::text(format!(
        "Published {slug} {id}.\n```json\n{}\n```",
        stringify(result)
    )))
}

async fn roll_dice(args: ToolArgs) -> Result<ToolResponse> {
    let req = &args.req;
    let sides = args.input.get("sides").and_then(Value::as_i64);
    let sides = sides.unwrap_or(6);
    let result = (random() * sides as f64).floor() as i64 + 1;
    log::info(format!(
        "Dice Roll MCP Tool rolled a {sides} sided die and got a {result}"
    ));
    let data = document! {
        "sides": sides,
        "result": result,
        "user": own_id(req).map(Value::from),
    };
    let create = Create::new("rolls", data)
        .draft(true)
        .override_access(args.mcp.override_access)
        .req(req);
    req.cms.create(create).await?;
    Ok(ToolResponse::text(format!(
        "# Dice Roll Result\n\n**Sides:** {sides}\n**Result:** {result}\n\n🎲 You rolled a **{result}** on a {sides}-sided die!"
    )))
}

fn roll_scored(args: ToolArgs) -> ToolResponse {
    let sides = args.input.get("sides").cloned().unwrap_or_default();
    ToolResponse::text(format!("rolled {}", sides.to_text()))
        .structured_content(json!({ "result": 4, "sides": sides }))
}

fn after_tool_call(args: AfterToolCallArgs) -> ToolResponse {
    if args.tool_name != "scoredRoll" || args.input.prop("sides").is(3) {
        return args.response;
    }
    ToolResponse {
        content: vec![json!({ "type": "text", "text": "hook replaced the text" })],
        ..args.response
    }
    .structured_content(json!({ "result": 1, "rolledBy": "hook", "sides": 1 }))
}

async fn echo(args: PromptArgs) -> Result<PromptResponse> {
    let req = &args.req;
    let message = args.input.text("message").unwrap_or_default();
    log::info(format!("Echo Prompt was sent: {message}"));
    let modified = format!("This prompt was sent: {message}");
    let id = own_id(req).map(Value::from);
    let data = document! { "original": message, "modified": modified, "user": id };
    let create = Create::new("modified-prompts", data)
        .draft(true)
        .override_access(false)
        .req(req);
    req.cms.create(create).await?;
    Ok(PromptResponse::new()
        .user(modified)
        .assistant(format!("This prompt was sent by userId: {}", id.to_text())))
}

async fn read_resource(args: ResourceArgs, text: String) -> Result<ResourceResponse> {
    let ResourceArgs { req, uri, .. } = args;
    let id = own_id(&req).map(Value::from);
    let data = document! { "uri": uri, "content": text, "user": id };
    let create = Create::new("returned-resources", data)
        .draft(true)
        .override_access(false)
        .req(&req);
    req.cms.create(create).await?;
    let requested = format!("This was requested by user: {}", id.to_text());
    Ok(ResourceResponse::text(uri.as_str(), text).and_text(uri, requested))
}

fn hints(title: &str) -> Document {
    document! {
        "title": title,
        "destructiveHint": false,
        "idempotentHint": false,
        "openWorldHint": false,
        "readOnlyHint": false,
    }
}

fn users() -> McpEntity {
    let entity = McpEntity::new().description("User accounts.");
    [
        "auth",
        "forgotPassword",
        "login",
        "resetPassword",
        "unlock",
        "verify",
    ]
    .into_iter()
    .fold(entity, |entity, tool| entity.tool(tool, McpTool::new()))
}

fn posts() -> McpEntity {
    McpEntity::new()
        .description("This is a Payload collection with Post documents.")
        .override_response(override_posts)
        .tool(
            "find",
            McpTool::new()
                .annotations(document! { "title": "Find Posts" })
                .description(
                    "Find blog posts. Pass an `id` to fetch one; omit it to list with pagination.",
                ),
        )
        .tool(
            "publish",
            McpTool::new()
                .annotations(hints("Publish Post"))
                .description("Publish a draft post by ID.")
                .input(json!({
                    "type": "object",
                    "properties": {
                        "id": { "type": "string", "description": "The post ID to publish." },
                    },
                    "required": ["id"],
                }))
                .handler(publish),
        )
}

fn dice_roll() -> McpTool {
    McpTool::new()
        .annotations(hints("Dice Roll"))
        .description("Rolls a virtual dice with a specified number of sides")
        .input(json!({
            "type": "object",
            "properties": {
                "sides": {
                    "description": "Number of sides on the dice (default: 6)",
                    "default": 6,
                    "type": "integer",
                    "minimum": 2,
                    "maximum": 1000,
                },
            },
        }))
        .handler(roll_dice)
}

fn scored_roll() -> McpTool {
    McpTool::new()
        .description("Rolls a die and returns a structured result.")
        .input(json!({
            "type": "object",
            "properties": {
                "sides": { "type": "integer", "minimum": 2, "maximum": 1000 },
            },
            "required": ["sides"],
        }))
        .output(json!({
            "type": "object",
            "properties": {
                "result": { "type": "integer" },
                "sides": { "type": "integer" },
            },
            "required": ["result", "sides"],
        }))
        .override_response(|_: OverrideResponseArgs| {
            ToolResponse::text("override replaced the text")
        })
        .handler(roll_scored)
}

fn data() -> McpResource {
    McpResource::new()
        .description("Data is a resource that contains special data.")
        .mime_type("text/plain")
}

pub fn mcp() -> Plugin {
    let options = McpOptions::new()
        .collection("users", users())
        .collection(
            "field-types",
            McpEntity::new().description(
                "A collection covering all Payload field types for MCP schema testing.",
            ),
        )
        .collection(
            "pages",
            McpEntity::new().description("Pages with block-based layouts."),
        )
        .collection("posts", posts())
        .collection(
            "media",
            McpEntity::new()
                .description("This is a Payload collection with Media documents.")
                .without_tool("delete"),
        )
        .collection("rolls", McpEntity::new().without_tool("create"))
        .global(
            "site-settings",
            McpEntity::new()
                .description("Site-wide configuration settings.")
                .tool(
                    "find",
                    McpTool::new().annotations(document! { "title": "Find Site Settings" }),
                ),
        )
        .max_request_body_size(5 * 1024 * 1024_usize)
        .server_info(document! { "name": "My Custom MCP Server", "version": "1.0.0" })
        .oauth(false)
        .after_tool_call(after_tool_call)
        .tool(
            "hiddenTool",
            McpTool::new()
                .access(|_| false)
                .description("This tool should be hidden by its access callback")
                .handler(|_: ToolArgs| ToolResponse::text("hidden")),
        )
        .tool("diceRoll", dice_roll())
        .tool("scoredRoll", scored_roll())
        .prompt(
            "echo",
            McpPrompt::new()
                .args_schema(json!({
                    "type": "object",
                    "properties": { "message": { "type": "string" } },
                    "required": ["message"],
                }))
                .description("Creates a prompt to process a message")
                .title("Echo Prompt")
                .handler(echo),
        )
        .resource(
            "data",
            data()
                .title("Data")
                .uri("data://app")
                .handler(|args: ResourceArgs| read_resource(args, "My special data.".into())),
        )
        .resource(
            "dataByID",
            data()
                .title("Data By ID")
                .uri("data://app/{id}")
                .handler(|args: ResourceArgs| {
                    let id = args.params.prop("id").to_text();
                    read_resource(args, format!("My special data for ID: {id}"))
                }),
        );
    mcp_plugin(options)
}
