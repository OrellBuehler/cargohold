use cargohold::{
    AccessArgs, Config, Create, Document, Endpoint, Function, LlmInstructions, LocalApi,
    LocaleConfig, Localization, Plugin, Result, TypescriptConfig, UpdateById, Value, document,
    js::{Assign, Js, Prop, list_of, log, random, stringify},
    json, json_response,
    plugins::mcp::{
        AfterToolCallArgs, McpEntity, McpOptions, McpPrompt, McpResource, McpTool,
        OverrideResponseArgs, PromptArgs, PromptResponse, ResourceArgs, ResourceResponse, ToolArgs,
        ToolResponse, mcp_plugin,
    },
};
use http::StatusCode;

use crate::apps::plugin_mcp::{
    collections::{
        field_types, media, modified_prompts, pages, posts, products, returned_resources, rolls,
        users,
    },
    globals::site_settings,
    rbac::test_rbac_plugin,
};

fn posts_override_response(mut args: OverrideResponseArgs) -> ToolResponse {
    log::info("[Override MCP response for Posts]:");
    args.response
        .content
        .push(json!({ "type": "text", "text": "Override MCP response for Posts!" }));
    args.response
}

async fn publish_handler(args: ToolArgs) -> Result<ToolResponse> {
    let result = args
        .req
        .cms
        .update_by_id(
            UpdateById::new(
                args.slug.to_string(),
                args.input.prop("id").to_id(),
                document! { "_status": "published" },
            )
            .req(&args.req)
            .override_access(args.mcp.override_access),
        )
        .await?;
    Ok(ToolResponse::text(format!(
        "Published {} {}.\n```json\n{}\n```",
        args.slug,
        args.input.prop("id").to_text(),
        stringify(&result)
    )))
}

fn after_tool_call(args: AfterToolCallArgs) -> ToolResponse {
    if args.tool_name != "scoredRoll" {
        return args.response;
    }
    if args.input.has("sides") && args.input.prop("sides").is(3) {
        return args.response;
    }
    ToolResponse {
        content: list_of(json!([{ "type": "text", "text": "hook replaced the text" }])),
        structured_content: Some(json!({ "result": 1, "rolledBy": "hook", "sides": 1 })),
        ..args.response
    }
}

async fn dice_roll_handler(args: ToolArgs) -> Result<ToolResponse> {
    let result = (random() * args.input.prop("sides").to_number()).floor() + 1.0;
    log::info(format!(
        "Dice Roll MCP Tool rolled a {} sided die and got a {}",
        args.input.prop("sides").to_text(),
        result.to_text()
    ));
    args.req
        .cms
        .create(
            Create::new(
                "rolls",
                Document::new()
                    .with("sides", args.input.prop("sides"))
                    .with("result", result)
                    .with("user", args.req.user.prop("id")),
            )
            .req(&args.req)
            .draft(true)
            .override_access(args.mcp.override_access),
        )
        .await?;
    Ok(ToolResponse::text(format!(
        "# Dice Roll Result\n\n**Sides:** {}\n**Result:** {}\n\n🎲 You rolled \
        a **{}** on a {}-sided die!",
        args.input.prop("sides").to_text(),
        result.to_text(),
        result.to_text(),
        args.input.prop("sides").to_text()
    )))
}

async fn echo_handler(args: PromptArgs) -> Result<PromptResponse> {
    log::info(format!(
        "Echo Prompt was sent: {}",
        args.input.prop("message").to_text()
    ));
    let modified_prompt = format!(
        "This prompt was sent: {}",
        args.input.prop("message").to_text()
    );
    args.req
        .cms
        .create(
            Create::new(
                "modified-prompts",
                Document::new()
                    .with("original", args.input.prop("message"))
                    .with("modified", &modified_prompt)
                    .with("user", args.req.user.prop("id")),
            )
            .req(&args.req)
            .draft(true),
        )
        .await?;
    Ok(PromptResponse::new()
        .user(modified_prompt.to_string())
        .assistant(format!(
            "This prompt was sent by userId: {}",
            args.req.user.prop("id").to_text()
        )))
}

async fn data_handler(args: ResourceArgs) -> Result<ResourceResponse> {
    log::info("Data resource was requested");
    args.req
        .cms
        .create(
            Create::new(
                "returned-resources",
                Document::new()
                    .with("uri", &args.uri)
                    .with("content", "My special data.")
                    .with("user", args.req.user.prop("id")),
            )
            .req(&args.req)
            .draft(true),
        )
        .await?;
    Ok(
        ResourceResponse::text(args.uri.as_str(), "My special data.").and_text(
            args.uri,
            format!(
                "This was requested by user: {}",
                args.req.user.prop("id").to_text()
            ),
        ),
    )
}

async fn data_by_id_handler(args: ResourceArgs) -> Result<ResourceResponse> {
    log::info("Data by ID resource was requested");
    let text = format!(
        "My special data for ID: {}",
        args.params.prop("id").to_text()
    );
    args.req
        .cms
        .create(
            Create::new(
                "returned-resources",
                Document::new()
                    .with("uri", &args.uri)
                    .with("content", &text)
                    .with("user", args.req.user.prop("id")),
            )
            .req(&args.req)
            .draft(true),
        )
        .await?;
    Ok(
        ResourceResponse::text(args.uri.as_str(), text.to_string()).and_text(
            args.uri,
            format!(
                "This was requested by user: {}",
                args.req.user.prop("id").to_text()
            ),
        ),
    )
}

fn injecting_plugin(place: &'static str) -> Plugin {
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

pub fn config(config: Config) -> Config {
    config
        .endpoint(Endpoint::get("/health", |_| {
            json_response(StatusCode::OK, &json!({ "status": "ok" }))
        }))
        .collection(users::users())
        .collection(media::media())
        .collection(media::dispatch_media())
        .collection(posts::posts())
        .collection(products::products())
        .collection(rolls::rolls())
        .collection(modified_prompts::modified_prompts())
        .collection(returned_resources::returned_resources())
        .collection(pages::pages())
        .collection(field_types::field_types())
        .localization(
            Localization::new(
                vec![
                    LocaleConfig::new("en", "English"),
                    LocaleConfig::new("es", "Spanish"),
                    LocaleConfig::new("fr", "French"),
                ],
                "en",
            )
            .fallback(true),
        )
        .global(site_settings::site_settings())
        .llm_instructions(LlmInstructions {
            access: Some(Function::new(|args: AccessArgs| {
                args.req.user.prop("email").is("dev@payloadcms.com")
            })),
            ..LlmInstructions::default()
        })
        .plugin(test_rbac_plugin())
        .plugin(injecting_plugin("before"))
        .plugin(mcp_plugin(
            McpOptions::new()
                .collection(
                    "users",
                    McpEntity::new()
                        .description("User accounts.")
                        .tool("auth", McpTool::new())
                        .tool("forgotPassword", McpTool::new())
                        .tool("login", McpTool::new())
                        .tool("resetPassword", McpTool::new())
                        .tool("unlock", McpTool::new())
                        .tool("verify", McpTool::new()),
                )
                .collection(
                    "field-types",
                    McpEntity::new().description("A collection covering all Payload field types for MCP schema testing."),
                )
                .collection(
                    "pages",
                    McpEntity::new().description("Pages with block-based layouts."),
                )
                .collection(
                    "posts",
                    McpEntity::new()
                        .description("This is a Payload collection with Post documents.")
                        .override_response(posts_override_response)
                        .tool(
                            "find",
                            McpTool::new()
                                .annotations(document! { "title": "Find Posts" })
                                .description(
                                    "Find blog posts. Pass an `id` to fetch one; omit it to list with \
        pagination.",
                                ),
                        )
                        .tool(
                            "publish",
                            McpTool::new()
                                .annotations(document! {
                                    "title": "Publish Post",
                                    "destructiveHint": false,
                                    "idempotentHint": false,
                                    "openWorldHint": false,
                                    "readOnlyHint": false,
                                })
                                .description("Publish a draft post by ID.")
                                .input(json!({
                                    "type": "object",
                                    "properties": {
                                        "id": { "type": "string", "description": "The post ID to publish." },
                                    },
                                    "required": ["id"],
                                }))
                                .handler(publish_handler),
                        ),
                )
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
                .max_request_body_size(5242880_usize)
                .server_info(document! { "name": "My Custom MCP Server", "version": "1.0.0" })
                .oauth(false)
                .after_tool_call(after_tool_call)
                .tool(
                    "hiddenTool",
                    McpTool::new()
                        .access(|_| false)
                        .description("This tool should be hidden by its access callback")
                        .handler(|_| ToolResponse::text("hidden")),
                )
                .tool(
                    "diceRoll",
                    McpTool::new()
                        .annotations(document! {
                            "title": "Dice Roll",
                            "destructiveHint": false,
                            "idempotentHint": false,
                            "openWorldHint": false,
                            "readOnlyHint": false,
                        })
                        .description("Rolls a virtual dice with a specified number of sides")
                        .input(json!({
                            "type": "object",
                            "properties": {
                                "sides": {
                                    "default": 6,
                                    "description": "Number of sides on the dice (default: 6)",
                                    "type": "integer",
                                    "minimum": 2,
                                    "maximum": 1000,
                                },
                            },
                        }))
                        .handler(dice_roll_handler),
                )
                .tool(
                    "scoredRoll",
                    McpTool::new()
                        .description("Rolls a die and returns a structured result.")
                        .input(json!({
                            "type": "object",
                            "properties": { "sides": { "type": "integer", "minimum": 2, "maximum": 1000 } },
                            "required": ["sides"],
                        }))
                        .output(json!({
                            "type": "object",
                            "properties": {
                                "result": {
                                    "type": "integer",
                                    "minimum": -9007199254740991_i64,
                                    "maximum": 9007199254740991_i64,
                                },
                                "sides": {
                                    "type": "integer",
                                    "minimum": -9007199254740991_i64,
                                    "maximum": 9007199254740991_i64,
                                },
                            },
                            "required": ["result", "sides"],
                        }))
                        .override_response(|_| ToolResponse::text("override replaced the text"))
                        .handler(|args: ToolArgs| {
                            ToolResponse::text(format!("rolled {}", args.input.prop("sides").to_text())).structured_content(Some(Value::from(
                                Document::new()
                                    .with("result", 4)
                                    .with("sides", args.input.prop("sides")),
                            )))
                        }),
                )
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
                        .handler(echo_handler),
                )
                .resource(
                    "data",
                    McpResource::new()
                        .description("Data is a resource that contains special data.")
                        .handler(data_handler)
                        .mime_type("text/plain")
                        .title("Data")
                        .uri("data://app"),
                )
                .resource(
                    "dataByID",
                    McpResource::new()
                        .description("Data is a resource that contains special data.")
                        .handler(data_by_id_handler)
                        .mime_type("text/plain")
                        .title("Data By ID")
                        .uri("data://app/{id}"),
                ),
        ))
        .plugin(injecting_plugin("after"))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
