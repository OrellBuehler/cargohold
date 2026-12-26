use std::env;

use cargohold::{
    AutoLogin, Block, Config, TypescriptDeclare, ValidateArgs, Validity, Value, languages,
    plugins::mcp::{McpOptions, mcp_plugin},
    radio,
    richtext::*,
    sharp_transformer, text,
};

const WITHOUT_DEFAULTS: &[&str] = &[
    "database/migrate-to-blocks-as-json",
    "database/migrate-to-blocks-as-json/GENERATED_after_migration.config",
];

const WITHOUT_MCP: &[&str] = &["compound-index-require-exists", "llm-instructions"];

fn default_editor() -> Lexical {
    let link = link_feature().fields(|args| {
        let mut fields = args.default_fields;
        fields.push(text("description").into());
        fields
    });
    let radios = [
        ("option1", "Option 1"),
        ("option2", "Option 2"),
        ("option3", "Option 3"),
    ];
    let not_the_second = |args: ValidateArgs| match args.value.as_ref().and_then(Value::as_str) {
        Some("option2") => Validity::from("Cannot be option2"),
        _ => Validity::Valid,
    };
    let my_block = Block::new("myBlock")
        .field(text("someText"))
        .field(text("someTextRequired").required())
        .field(radio("radios", radios).validate(not_the_second));
    lexical()
        .feature(paragraph_feature())
        .feature(relationship_feature())
        .feature(link)
        .feature(checklist_feature())
        .feature(unordered_list_feature())
        .feature(ordered_list_feature())
        .feature(align_feature())
        .feature(blockquote_feature())
        .feature(bold_feature())
        .feature(italic_feature())
        .feature(upload_feature().collection("media", [text("alt").into()]))
        .feature(underline_feature())
        .feature(strikethrough_feature())
        .feature(subscript_feature())
        .feature(superscript_feature())
        .feature(inline_code_feature())
        .feature(inline_toolbar_feature())
        .feature(tree_view_feature())
        .feature(heading_feature())
        .feature(indent_feature())
        .feature(blocks_feature().block(my_block))
}

pub fn with_defaults(app: &str, mut config: Config) -> Config {
    if let Ok(base_path) = env::var("NEXT_BASE_PATH") {
        config.settings.base_path = base_path;
    }
    if WITHOUT_DEFAULTS.contains(&app) {
        return config;
    }
    let settings = &mut config.settings;
    if settings.admin.auto_login.is_unset() {
        settings.admin.auto_login = match env::var("PAYLOAD_PUBLIC_DISABLE_AUTO_LOGIN").as_deref() {
            Ok("true") => false.into(),
            _ => AutoLogin {
                email: Some("dev@payloadcms.com".into()),
                ..AutoLogin::default()
            }
            .into(),
        };
    }
    if settings.editor.is_none() {
        settings.editor = Some(default_editor().into());
    }
    if settings.i18n.supported_languages.is_empty() {
        settings.i18n.supported_languages =
            [languages::de(), languages::en(), languages::es()].into();
    }
    if settings.upload.transformers.is_empty() {
        settings.upload.transformers = vec![sharp_transformer().into()];
    }
    if settings.typescript.declare.is_unset() {
        settings.typescript.declare = TypescriptDeclare {
            ignore_ts_error: true,
        }
        .into();
    }
    if !WITHOUT_MCP.contains(&app) && config.plugin_options::<McpOptions>().is_none() {
        return config.plugin(mcp_plugin(McpOptions::new()));
    }
    config
}
