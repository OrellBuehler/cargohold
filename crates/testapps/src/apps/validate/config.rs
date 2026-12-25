use cargohold::{
    AdminConfig, AutoLogin, Collection, Config, FilterLocalesArgs, Jobs, LocaleConfig,
    Localization, Operation, Task, TaskArgs, TaskOutput, Upload, UploadConfig, Value, text,
};

use crate::apps::{
    types::config,
    validate::{blocks, collections, collections::input_schema, globals, shared::is_on},
};

fn validation_write_guard_probe_handler(_: TaskArgs) -> TaskOutput {
    TaskOutput::default()
}

fn filter_available_locales(args: FilterLocalesArgs) -> Vec<LocaleConfig> {
    let req = &args.req;
    let mut locales = args.locales;
    if is_on(req, "excludeNonEnglishValidationLocales")
        && req.operation == Some(Operation::Validate)
    {
        locales.retain(|locale| locale.code == "en");
    } else if let Some(Value::Array(available)) = req.context.get("availableLocaleCodes") {
        locales.retain(|locale| available.iter().any(|code| *code == locale.code));
    }
    locales
}

fn validation_write_targets() -> Collection {
    Collection::new("validation-write-targets")
        .field(text("title").required())
        .versions(true)
}

fn validation_uploads() -> Collection {
    Collection::new("validation-uploads")
        .upload(Upload::new().static_dir("validation-uploads"))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().auto_login(AutoLogin {
            email: Some("dev@payloadcms.com".into()),
            password: Some("test".into()),
            ..AutoLogin::default()
        }))
        .block(blocks::default_draft_validation_block())
        .collection(collections::validation_collection())
        .collection(collections::validation_fallback_collection())
        .collection(collections::validation_where_collection())
        .collection(collections::publish_collection())
        .collection(collections::default_draft_publish_collection())
        .collection(collections::default_draft_publish_upload_collection())
        .collection(collections::validation_custom_buttons_collection())
        .collection(collections::validation_denied_collection())
        .collection(collections::validation_non_localized_collection())
        .collection(config::users())
        .collection(collections::validation_auth_collection())
        .collection(collections::validation_custom_id_collection())
        .collection(collections::validation_empty_collection())
        .collection(collections::validation_unique_collection())
        .collection(validation_write_targets())
        .collection(validation_uploads())
        .collection(input_schema::input_schema_collection())
        .globals(globals::validation_globals())
        .jobs(Jobs::new().delete_job_on_complete(false).tasks([
            Task::new("validationWriteGuardProbe").handler(validation_write_guard_probe_handler),
        ]))
        .localization(
            Localization::new(
                vec![
                    LocaleConfig::new("en", "English"),
                    LocaleConfig::new("es", "Spanish"),
                    LocaleConfig::new("de", "German").fallback_locale(["en"]),
                    LocaleConfig::new("fr", "French"),
                ],
                "en",
            )
            .filter_available_locales(filter_available_locales),
        )
        .upload(
            UploadConfig::new()
                .temp_file_dir("validation-temp-files")
                .use_temp_files(true),
        )
}
