use std::{env, sync::Arc};

use async_trait::async_trait;
use cargohold::{
    AutoLogin, Component, Config, Editor, EditorComponents, Result, RichTextEditor,
    TypescriptDeclare, ValidateArgs, Validity, Value, languages,
};

const WITHOUT_DEFAULTS: &[&str] = &[
    "database/migrate-to-blocks-as-json",
    "database/migrate-to-blocks-as-json/GENERATED_after_migration.config",
];

struct PlainEditor;

#[async_trait]
impl RichTextEditor for PlainEditor {
    fn name(&self) -> &str {
        "plain"
    }

    fn components(&self) -> EditorComponents {
        EditorComponents {
            cell: Component::Disabled,
            diff: None,
            field: Component::Disabled,
        }
    }

    fn llm_instructions(&self) -> Option<Editor> {
        Some(Editor(Arc::new(Self)))
    }

    async fn validate(&self, args: ValidateArgs) -> Result<Validity> {
        let is_empty = args.value.as_ref().is_none_or(Value::is_null);
        if args.field.required && is_empty {
            return Ok(args.req.t("validation:required").into());
        }
        Ok(Validity::Valid)
    }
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
        settings.editor = Some(Editor(Arc::new(PlainEditor)));
    }
    if settings.i18n.supported_languages.is_empty() {
        settings.i18n.supported_languages =
            [languages::de(), languages::en(), languages::es()].into();
    }
    if settings.typescript.declare.is_unset() {
        settings.typescript.declare = TypescriptDeclare {
            ignore_ts_error: true,
        }
        .into();
    }
    config
}
